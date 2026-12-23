//! Core data types shared by the UI, the lighting engine, and the driver.

use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];

// ---------------------------------------------------------------------------
// Colour helpers
// ---------------------------------------------------------------------------

pub fn hex_to_rgb(hex: &str) -> Rgb {
    let s = hex.trim().trim_start_matches('#');
    if s.len() < 6 {
        return [0, 0, 0];
    }
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&s[range], 16).unwrap_or(0)
    };
    [parse(0..2), parse(2..4), parse(4..6)]
}

pub fn rgb_to_hex(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

pub fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round().clamp(0.0, 255.0) as u8,
    ]
}

pub fn scale_rgb(rgb: Rgb, factor: f32) -> Rgb {
    let f = factor.max(0.0);
    [
        (rgb[0] as f32 * f).round().clamp(0.0, 255.0) as u8,
        (rgb[1] as f32 * f).round().clamp(0.0, 255.0) as u8,
        (rgb[2] as f32 * f).round().clamp(0.0, 255.0) as u8,
    ]
}

pub fn add_rgb(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let amount = amount.clamp(0.0, 1.0);
    [
        (a[0] as f32 + b[0] as f32 * amount).round().clamp(0.0, 255.0) as u8,
        (a[1] as f32 + b[1] as f32 * amount).round().clamp(0.0, 255.0) as u8,
        (a[2] as f32 + b[2] as f32 * amount).round().clamp(0.0, 255.0) as u8,
    ]
}

pub fn rgb_to_color32(rgb: Rgb) -> eframe::egui::Color32 {
    eframe::egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn color32_to_rgb(c: eframe::egui::Color32) -> Rgb {
    [c.r(), c.g(), c.b()]
}

// ---------------------------------------------------------------------------
// Devices
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DeviceCategory {
    Mouse,
    Keyboard,
    Headset,
    Mousepad,
    Controller,
    Monitor,
    Accessory,
    Speaker,
    Microphone,
    Keypad,
    Laptop,
    Other,
}

impl DeviceCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Keyboard => "Keyboard",
            Self::Headset => "Headset",
            Self::Mousepad => "Mousepad",
            Self::Controller => "Controller",
            Self::Monitor => "Monitor",
            Self::Accessory => "Accessory",
            Self::Speaker => "Speaker",
            Self::Microphone => "Microphone",
            Self::Keypad => "Keypad",
            Self::Laptop => "Laptop",
            Self::Other => "Device",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Mouse => "MS",
            Self::Keyboard => "KB",
            Self::Headset => "HS",
            Self::Mousepad => "MP",
            Self::Controller => "CT",
            Self::Monitor => "MON",
            Self::Accessory => "ACC",
            Self::Speaker => "SPK",
            Self::Microphone => "MIC",
            Self::Keypad => "KP",
            Self::Laptop => "PC",
            Self::Other => "DEV",
        }
    }

    pub fn is_audio(self) -> bool {
        matches!(self, Self::Headset | Self::Speaker | Self::Microphone)
    }

    pub fn from_catalog_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "mouse" => Self::Mouse,
            "keyboard" => Self::Keyboard,
            "headset" => Self::Headset,
            "mousepad" => Self::Mousepad,
            "controller" => Self::Controller,
            "monitor" => Self::Monitor,
            "accessory" => Self::Accessory,
            "speaker" => Self::Speaker,
            "microphone" => Self::Microphone,
            "keypad" => Self::Keypad,
            "laptop" => Self::Laptop,
            _ => Self::Other,
        }
    }

    pub fn all() -> [DeviceCategory; 11] {
        [
            Self::Keyboard,
            Self::Mouse,
            Self::Headset,
            Self::Mousepad,
            Self::Controller,
            Self::Speaker,
            Self::Microphone,
            Self::Accessory,
            Self::Monitor,
            Self::Keypad,
            Self::Other,
        ]
    }

    /// Human names for Chroma apps and profile links.
    pub fn prominent_controls(self) -> &'static [&'static str] {
        match self {
            Self::Keyboard => &["Esc", "F1", "F2", "Caps Lock", "Tab", "Q", "W", "E", "R", "A", "S", "D", "F", "Left Shift", "Left Ctrl", "Left Alt", "Space", "F12", "Left Meta"],
            Self::Mouse => &["Left Click", "Right Click", "Middle Click", "Scroll Up", "Scroll Down", "Back (M4)", "Forward (M5)", "DPI Clutch", "DPI Up", "DPI Down", "Profile Button", "Scroll Mode"],
            Self::Headset | Self::Speaker => &["Mic Mute Button", "Volume Wheel", "Game / Chat Wheel", "Power Button"],
            Self::Controller => &["M1 Back Paddle", "M2 Back Paddle", "M3 Back Paddle", "M4 Back Paddle", "Share Button"],
            _ => &["Primary Button", "Secondary Button", "Mode Button"],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LayoutKind {
    Keyboard,
    Mouse,
    HeadsetRing,
    Mousepad,
    Controller,
    Speaker,
    Generic,
}

impl LayoutKind {
    pub fn mesh_zones(self) -> usize {
        match self {
            Self::Keyboard => 75,
            Self::Mouse => 8,
            Self::HeadsetRing => 9,
            Self::Mousepad => 28,
            Self::Controller => 12,
            Self::Speaker => 10,
            Self::Generic => 12,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "Keyboard",
            Self::Mouse => "Mouse",
            Self::HeadsetRing => "Headset",
            Self::Mousepad => "Mousepad",
            Self::Controller => "Controller",
            Self::Speaker => "Speaker",
            Self::Generic => "Device",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Capabilities {
    pub lighting: bool,
    pub per_key: bool,
    /// Hardware lighting zones (brightness/effect targets).
    pub zones: u8,
    pub dpi: bool,
    pub polling_rates: Vec<u16>,
    pub remap: bool,
    pub macros: bool,
    pub game_mode: bool,
    pub hypershift: bool,
    pub rapid_trigger: bool,
    pub analog: bool,
    pub onboard_profiles: u8,
    pub audio: bool,
    pub spatial_audio: bool,
    pub haptics: bool,
    pub microphone: bool,
    pub battery: bool,
    pub wireless: bool,
    pub scroll_wheel: bool,
    pub calibration: bool,
    /// Standard HID boot-keyboard LED output report (Num/Caps/Scroll indicators).
    #[serde(default)]
    pub standard_leds: bool,
    /// Button count read from the standard HID report descriptor (0 = not reported).
    #[serde(default)]
    pub buttons: u8,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            lighting: true,
            per_key: false,
            zones: 1,
            dpi: false,
            polling_rates: Vec::new(),
            remap: false,
            macros: false,
            game_mode: false,
            hypershift: false,
            rapid_trigger: false,
            analog: false,
            onboard_profiles: 1,
            audio: false,
            spatial_audio: false,
            haptics: false,
            microphone: false,
            battery: false,
            wireless: false,
            scroll_wheel: false,
            calibration: false,
            standard_leds: false,
            buttons: 0,
        }
    }
}

impl Capabilities {
    pub fn chips(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.per_key {
            out.push("Per-key RGB".into());
        } else if self.lighting {
            out.push(format!("{}-zone RGB", self.zones.max(1)));
        }
        if self.dpi {
            out.push("DPI stages".into());
        }
        if let Some(top) = self.polling_rates.iter().max() {
            out.push(format!("{top} Hz"));
        }
        if self.remap {
            out.push("Remap".into());
        }
        if self.macros {
            out.push("Macros".into());
        }
        if self.hypershift {
            out.push("Hypershift".into());
        }
        if self.rapid_trigger {
            out.push("Rapid Trigger".into());
        }
        if self.audio {
            out.push("Audio".into());
        }
        if self.spatial_audio {
            out.push("THX Spatial".into());
        }
        if self.haptics {
            out.push("Sensa HD".into());
        }
        if self.battery || self.wireless {
            out.push("Wireless".into());
        }
        if self.standard_leds {
            out.push("Keyboard LEDs".into());
        }
        if self.buttons > 0 {
            out.push(format!("{} buttons", self.buttons));
        }
        out
    }

    pub fn summary(&self) -> String {
        let chips = self.chips();
        if chips.is_empty() {
            "Generic HID".into()
        } else {
            chips.join(" · ")
        }
    }
}

/// Hardware brand behind a device backend.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Brand {
    #[default]
    Razer,
    Logitech,
    RedDragon,
}

impl Brand {
    pub fn label(self) -> &'static str {
        match self {
            Self::Razer => "Razer",
            Self::Logitech => "Logitech",
            Self::RedDragon => "RedDragon",
        }
    }

    pub fn backend_label(self) -> &'static str {
        match self {
            Self::Razer => "Razer HID protocol",
            Self::Logitech => "Logitech HID++ 2.0",
            Self::RedDragon => "Standard USB HID",
        }
    }
}

pub fn default_razer_vendor() -> u16 {
    0x1532
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeviceSpec {
    pub pid: u16,
    pub name: String,
    pub category: DeviceCategory,
    pub layout: LayoutKind,
    pub capabilities: Capabilities,
    pub catalog_source: String,
    #[serde(default)]
    pub brand: Brand,
    #[serde(default = "default_razer_vendor")]
    pub vendor_id: u16,
}

impl DeviceSpec {
    pub fn pid_label(&self) -> String {
        if self.pid == 0 {
            "UNKNOWN".into()
        } else if self.brand == Brand::Razer {
            format!("0x{:04X}", self.pid)
        } else {
            format!("VID {:04X} · PID {:04X}", self.vendor_id, self.pid)
        }
    }

    pub fn mesh_zones(&self) -> usize {
        self.layout.mesh_zones()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeviceOrigin {
    /// A device found by the read-only HID scan. Devices come from real hardware only.
    Detected,
}

impl DeviceOrigin {
    pub fn label(self) -> &'static str {
        match self {
            Self::Detected => "DETECTED",
        }
    }

    pub fn is_detected(self) -> bool {
        matches!(self, Self::Detected)
    }
}

// ---------------------------------------------------------------------------
// Effects and lighting
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum EffectKind {
    Off,
    Static,
    Breathing,
    Spectrum,
    Wave,
    Reactive,
    Ripple,
    Starlight,
    Fire,
    Wheel,
    Gradient,
    Sweep,
    Morph,
}

impl EffectKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Spectrum => "Spectrum Cycling",
            Self::Wave => "Wave",
            Self::Reactive => "Reactive",
            Self::Ripple => "Ripple",
            Self::Starlight => "Starlight",
            Self::Fire => "Fire",
            Self::Wheel => "Wheel",
            Self::Gradient => "Gradient",
            Self::Sweep => "Sweep",
            Self::Morph => "Morph",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::Off => "Lights out.",
            Self::Static => "One unwavering colour across the zone.",
            Self::Breathing => "A calm pulse, about seven seconds per breath.",
            Self::Spectrum => "Slowly cycle through 16.8 million colours.",
            Self::Wave => "Rainbow light rolls along the device.",
            Self::Reactive => "Lights on press, then fades over short, medium, or long.",
            Self::Ripple => "A wave that spreads out from the centre.",
            Self::Starlight => "Twinkling stars in one colour or many.",
            Self::Fire => "Warm, flickering flames.",
            Self::Wheel => "Rainbow colours spin in a circle.",
            Self::Gradient => "Blend two colours across the LEDs.",
            Self::Sweep => "A bright band sweeps over a base colour.",
            Self::Morph => "Two colours trade places in a smooth loop.",
        }
    }

    pub fn all_quick() -> [EffectKind; 13] {
        [
            Self::Off,
            Self::Static,
            Self::Breathing,
            Self::Spectrum,
            Self::Wave,
            Self::Reactive,
            Self::Ripple,
            Self::Starlight,
            Self::Fire,
            Self::Wheel,
            Self::Gradient,
            Self::Sweep,
            Self::Morph,
        ]
    }

    pub fn all_studio() -> [EffectKind; 13] {
        [
            Self::Off,
            Self::Static,
            Self::Breathing,
            Self::Spectrum,
            Self::Wave,
            Self::Reactive,
            Self::Ripple,
            Self::Starlight,
            Self::Fire,
            Self::Wheel,
            Self::Gradient,
            Self::Sweep,
            Self::Morph,
        ]
    }

    pub fn is_software_rendered(self) -> bool {
        matches!(
            self,
            Self::Ripple | Self::Fire | Self::Gradient | Self::Sweep | Self::Morph
        )
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum WaveDirection {
    LeftToRight,
    RightToLeft,
}

impl WaveDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftToRight => "Left to right",
            Self::RightToLeft => "Right to left",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ReactiveMode {
    Short,
    Medium,
    Long,
}

impl ReactiveMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Short => "Short",
            Self::Medium => "Medium",
            Self::Long => "Long",
        }
    }

    pub fn speed_code(self) -> u8 {
        match self {
            Self::Short => 1,
            Self::Medium => 2,
            Self::Long => 3,
        }
    }

    pub fn decay_seconds(self) -> f32 {
        match self {
            Self::Short => 0.35,
            Self::Medium => 0.8,
            Self::Long => 1.6,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpatialMode {
    Competitive,
    Immersive,
    Environmental,
}

impl SpatialMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Competitive => "Competitive",
            Self::Immersive => "Immersive",
            Self::Environmental => "Environmental",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EffectParams {
    pub color1: Rgb,
    pub color2: Rgb,
    pub two_colors: bool,
    pub random_color: bool,
    pub speed: f32,
    pub direction: WaveDirection,
    pub reactive_mode: ReactiveMode,
}

impl Default for EffectParams {
    fn default() -> Self {
        Self {
            color1: [68, 240, 138],
            color2: [45, 212, 239],
            two_colors: false,
            random_color: false,
            speed: 1.0,
            direction: WaveDirection::LeftToRight,
            reactive_mode: ReactiveMode::Medium,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EffectSpec {
    pub kind: EffectKind,
    pub params: EffectParams,
}

impl Default for EffectSpec {
    fn default() -> Self {
        Self::preset(EffectKind::Wave)
    }
}

impl EffectSpec {
    pub fn preset(kind: EffectKind) -> Self {
        let mut params = EffectParams::default();
        match kind {
            EffectKind::Off => {}
            EffectKind::Static => {
                params.color1 = [68, 240, 138];
            }
            EffectKind::Breathing => {
                params.color1 = [162, 104, 255];
                params.color2 = [45, 212, 239];
            }
            EffectKind::Spectrum | EffectKind::Wave | EffectKind::Wheel => {}
            EffectKind::Reactive => {
                params.color1 = [20, 62, 42];
                params.color2 = [68, 240, 138];
                params.two_colors = true;
            }
            EffectKind::Ripple => {
                params.color1 = [45, 212, 239];
                params.color2 = [52, 82, 255];
                params.speed = 1.2;
            }
            EffectKind::Starlight => {
                params.color1 = [166, 242, 255];
                params.color2 = [255, 98, 204];
            }
            EffectKind::Fire => {
                params.color1 = [255, 122, 28];
                params.color2 = [255, 46, 24];
                params.speed = 1.2;
            }
            EffectKind::Gradient => {
                params.color1 = [54, 244, 170];
                params.color2 = [86, 92, 255];
                params.two_colors = true;
            }
            EffectKind::Sweep => {
                params.color1 = [16, 38, 58];
                params.color2 = [45, 212, 239];
                params.two_colors = true;
            }
            EffectKind::Morph => {
                params.color1 = [255, 86, 160];
                params.color2 = [45, 212, 239];
                params.two_colors = true;
                params.speed = 0.8;
            }
        }
        Self { kind, params }
    }

    pub fn with_color(mut self, color: Rgb) -> Self {
        self.params.color1 = color;
        self
    }

    pub fn summary(&self) -> String {
        match self.kind {
            EffectKind::Static => format!("Static · {}", rgb_to_hex(self.params.color1)),
            EffectKind::Breathing => {
                if self.params.two_colors {
                    format!("Breathing · {} → {}", rgb_to_hex(self.params.color1), rgb_to_hex(self.params.color2))
                } else {
                    format!("Breathing · {}", rgb_to_hex(self.params.color1))
                }
            }
            _ => self.kind.label().to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Add,
    Screen,
    Multiply,
    Overlay,
}

impl BlendMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Add => "Add",
            Self::Screen => "Screen",
            Self::Multiply => "Multiply",
            Self::Overlay => "Overlay",
        }
    }

    pub fn all() -> [BlendMode; 5] {
        [Self::Normal, Self::Add, Self::Screen, Self::Multiply, Self::Overlay]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EffectLayer {
    pub id: String,
    pub name: String,
    pub effect: EffectSpec,
    pub blend: BlendMode,
    pub opacity: f32,
    pub enabled: bool,
    pub locked: bool,
    /// Per-LED mask. Empty means "all LEDs". Missing entries count as true.
    pub mask: Vec<bool>,
}

impl EffectLayer {
    pub fn new(id: impl Into<String>, name: impl Into<String>, effect: EffectSpec) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            effect,
            blend: BlendMode::Normal,
            opacity: 1.0,
            enabled: true,
            locked: false,
            mask: Vec::new(),
        }
    }

    pub fn applies_to(&self, zone: usize) -> bool {
        self.mask.get(zone).copied().unwrap_or(true)
    }

    pub fn set_zone(&mut self, zone: usize, zones: usize, value: bool) {
        if self.mask.len() != zones {
            self.mask.resize(zones, true);
        }
        if let Some(slot) = self.mask.get_mut(zone) {
            *slot = value;
        }
    }

    pub fn fill_mask(&mut self, zones: usize, value: bool) {
        self.mask = vec![value; zones];
        if value {
            // An all-true mask is equivalent to the compact "all LEDs" form.
            self.mask.clear();
        }
    }

    pub fn invert_mask(&mut self, zones: usize) {
        let mut mask = vec![true; zones];
        for (i, slot) in mask.iter_mut().enumerate() {
            *slot = !self.applies_to(i);
        }
        self.mask = mask;
    }

    pub fn active_mask_count(&self, zones: usize) -> usize {
        (0..zones).filter(|z| self.applies_to(*z)).count()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Studio {
    pub layers: Vec<EffectLayer>,
    /// Per-LED paint strokes drawn on top of the layer stack.
    #[serde(default)]
    pub paint: Vec<Option<Rgb>>,
    /// Playback range in seconds. The preview loops between start and end.
    #[serde(default)]
    pub playback_start: f32,
    #[serde(default = "default_studio_playback_end")]
    pub playback_end: f32,
    /// Named saved effects built in the Studio.
    #[serde(default)]
    pub saved: Vec<SavedScene>,
}

fn default_studio_playback_end() -> f32 {
    6.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedScene {
    pub id: String,
    pub name: String,
    pub layers: Vec<EffectLayer>,
    /// Per-LED paint strokes exactly as painted on the canvas (one entry per LED zone).
    #[serde(default)]
    pub paint: Vec<Option<Rgb>>,
    /// Number of LED zones the strokes were painted on (the canvas size when saved).
    #[serde(default)]
    pub zones: usize,
    #[serde(default)]
    pub playback_start: f32,
    #[serde(default = "default_studio_playback_end")]
    pub playback_end: f32,
}

impl SavedScene {
    /// Snapshot the current Studio layers and paint strokes for `zones` LEDs. The strokes are
    /// stored at full canvas length so a saved effect always re-renders exactly as painted,
    /// whatever the later vector length of the live paint buffer was.
    pub fn capture(id: String, name: String, studio: &Studio, zones: usize) -> Self {
        let z = zones.max(1);
        let mut paint = studio.paint.clone();
        paint.resize(z, None);
        paint.truncate(z);
        Self {
            id,
            name,
            layers: studio.layers.clone(),
            paint,
            zones: z,
            playback_start: studio.playback_start,
            playback_end: studio.playback_end,
        }
    }

    /// Number of LEDs with a painted stroke in this saved effect.
    pub fn painted_count(&self) -> usize {
        self.paint.iter().filter(|p| p.is_some()).count()
    }

    /// Load this saved effect into the live Studio, resizing the paint buffer to `zones` so no
    /// stroke shifts to another LED.
    pub fn apply_to(&self, studio: &mut Studio, zones: usize) {
        let z = zones.max(1);
        let mut paint = self.paint.clone();
        paint.resize(z, None);
        paint.truncate(z);
        studio.layers = self.layers.clone();
        studio.paint = paint;
        studio.playback_start = self.playback_start;
        studio.playback_end = self.playback_end;
    }
}

impl Studio {
    pub fn clear_paint(&mut self) {
        self.paint.clear();
    }

    /// Length of the playback loop in seconds (at least 0.1 s).
    pub fn playback_len(&self) -> f32 {
        (self.playback_end - self.playback_start).max(0.1)
    }

    /// Preview time for a clock value, looping between playback start and end.
    pub fn loop_time(&self, clock: f32) -> f32 {
        self.playback_start + clock.rem_euclid(self.playback_len())
    }
}

impl Default for Studio {
    fn default() -> Self {
        let mut base = EffectLayer::new("layer-wash", "Aurora Wash", EffectSpec::preset(EffectKind::Gradient));
        base.blend = BlendMode::Normal;
        base.opacity = 0.95;

        let mut stars = EffectLayer::new("layer-stars", "Starfield", EffectSpec::preset(EffectKind::Starlight));
        stars.blend = BlendMode::Add;
        stars.opacity = 0.82;

        Self {
            layers: vec![stars, base],
            paint: Vec::new(),
            playback_start: 0.0,
            playback_end: 6.0,
            saved: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LightingSettings {
    pub enabled: bool,
    pub brightness: u8,
    pub effect: EffectSpec,
    pub idle_dim_seconds: u16,
    pub dim_brightness: u8,
    pub sleep_on_display_off: bool,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness: 100,
            effect: EffectSpec::preset(EffectKind::Wave),
            idle_dim_seconds: 300,
            dim_brightness: 20,
            sleep_on_display_off: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Performance, controls, audio, power
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SurfaceCalibration {
    Auto,
    RazerAtlas,
    Firefly,
    Goliathus,
    Strider,
    SphexV3,
    Custom,
}

impl SurfaceCalibration {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto / default",
            Self::RazerAtlas => "Razer Atlas",
            Self::Firefly => "Razer Firefly",
            Self::Goliathus => "Razer Goliathus",
            Self::Strider => "Razer Strider",
            Self::SphexV3 => "Razer Sphex V3",
            Self::Custom => "Custom surface",
        }
    }

    pub fn all() -> [Self; 7] {
        [Self::Auto, Self::RazerAtlas, Self::Firefly, Self::Goliathus, Self::Strider, Self::SphexV3, Self::Custom]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ScrollMode {
    Tactile,
    FreeSpin,
}

impl ScrollMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tactile => "Tactile",
            Self::FreeSpin => "Free-spin",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PerformanceSettings {
    pub dpi_stages: Vec<u32>,
    pub active_dpi_stage: usize,
    pub polling_rate: u16,
    pub lift_off: u8,
    pub surface: SurfaceCalibration,
    pub acceleration: bool,
    pub smart_reel: bool,
    pub scroll_mode: ScrollMode,
    pub game_mode: bool,
    pub snap_tap: bool,
    pub rapid_trigger: bool,
    pub rapid_trigger_sensitivity: f32,
    pub actuation_mm: f32,
    pub reset_mm: f32,
    pub hypershift: bool,
    pub onboard_profiles: u8,
    pub wireless_power_save: bool,
    pub sleep_minutes: u16,
    pub idle_lighting_minutes: u16,
    pub low_battery_threshold: u8,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            dpi_stages: vec![800, 1600, 3200, 6400],
            active_dpi_stage: 1,
            polling_rate: 1000,
            lift_off: 2,
            surface: SurfaceCalibration::Auto,
            acceleration: false,
            smart_reel: true,
            scroll_mode: ScrollMode::Tactile,
            game_mode: false,
            snap_tap: false,
            rapid_trigger: false,
            rapid_trigger_sensitivity: 1.0,
            actuation_mm: 1.2,
            reset_mm: 0.4,
            hypershift: true,
            onboard_profiles: 1,
            wireless_power_save: true,
            sleep_minutes: 5,
            idle_lighting_minutes: 5,
            low_battery_threshold: 15,
        }
    }
}

impl PerformanceSettings {
    pub fn current_dpi(&self) -> u32 {
        self.dpi_stages
            .get(self.active_dpi_stage)
            .or_else(|| self.dpi_stages.first())
            .copied()
            .unwrap_or(1600)
    }

    pub fn clamp(&mut self) {
        if self.dpi_stages.is_empty() {
            self.dpi_stages.push(1600);
        }
        if self.dpi_stages.len() > 5 {
            self.dpi_stages.truncate(5);
        }
        for dpi in &mut self.dpi_stages {
            *dpi = (*dpi).clamp(100, 50_000);
        }
        self.active_dpi_stage = self.active_dpi_stage.min(self.dpi_stages.len().saturating_sub(1));
        self.lift_off = self.lift_off.clamp(1, 10);
        self.rapid_trigger_sensitivity = self.rapid_trigger_sensitivity.clamp(0.1, 3.0);
        self.actuation_mm = self.actuation_mm.clamp(0.1, 4.0);
        self.reset_mm = self.reset_mm.clamp(0.1, 4.0).min(self.actuation_mm);
        self.low_battery_threshold = self.low_battery_threshold.clamp(5, 25);
        self.sleep_minutes = self.sleep_minutes.clamp(1, 60);
        self.idle_lighting_minutes = self.idle_lighting_minutes.clamp(1, 60);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum MappingAction {
    Default,
    Disabled,
    Hypershift,
    DpiClutch,
    DpiCycle,
    ProfileCycle,
    ScrollModeToggle,
    MediaPlayPause,
    MediaNextTrack,
    MediaPreviousTrack,
    MediaMute,
    Keystroke(String),
    Macro(String),
}

impl Default for MappingAction {
    fn default() -> Self {
        Self::Default
    }
}

impl MappingAction {
    pub fn label(&self) -> String {
        match self {
            Self::Default => "Default".into(),
            Self::Disabled => "Disabled".into(),
            Self::Hypershift => "Hypershift".into(),
            Self::DpiClutch => "DPI Clutch".into(),
            Self::DpiCycle => "DPI Cycle".into(),
            Self::ProfileCycle => "Profile Cycle".into(),
            Self::ScrollModeToggle => "Scroll Mode Toggle".into(),
            Self::MediaPlayPause => "Media: Play / Pause".into(),
            Self::MediaNextTrack => "Media: Next Track".into(),
            Self::MediaPreviousTrack => "Media: Previous Track".into(),
            Self::MediaMute => "Media: Mute".into(),
            Self::Keystroke(keys) => format!("Keystroke: {keys}"),
            Self::Macro(id) => format!("Macro: {id}"),
        }
    }

    pub fn all_choices() -> Vec<MappingAction> {
        vec![
            Self::Default,
            Self::Disabled,
            Self::Hypershift,
            Self::DpiClutch,
            Self::DpiCycle,
            Self::ProfileCycle,
            Self::ScrollModeToggle,
            Self::MediaPlayPause,
            Self::MediaNextTrack,
            Self::MediaPreviousTrack,
            Self::MediaMute,
            Self::Keystroke("Ctrl+C".into()),
        ]
    }
}

/// Mouse lighting effects that the Logitech 0x8070 firmware effects implement. `id` is the
/// firmware effect ID, not the per-zone effect index.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum MouseZoneEffect {
    Off,
    Static,
    Breathing,
    Cycle,
}

impl Default for MouseZoneEffect {
    fn default() -> Self {
        Self::Off
    }
}

impl MouseZoneEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Static => "Solid",
            Self::Breathing => "Breathing",
            Self::Cycle => "Cycle",
        }
    }

    pub fn id(self) -> u16 {
        match self {
            Self::Off => 0x0000,
            Self::Static => 0x0001,
            Self::Breathing => 0x000A,
            Self::Cycle => 0x0003,
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::Off, Self::Static, Self::Breathing, Self::Cycle]
    }
}

/// One lighting zone of a Logitech mouse (G502 HERO: DPI indicator and logo).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MouseZoneLighting {
    pub effect: MouseZoneEffect,
    pub color: Rgb,
    /// Cycle / breathing period in milliseconds.
    pub period_ms: u16,
    /// Brightness 1..=100. 100 means full brightness.
    pub intensity: u8,
}

impl Default for MouseZoneLighting {
    fn default() -> Self {
        Self {
            effect: MouseZoneEffect::Static,
            color: [0, 108, 255],
            period_ms: 8000,
            intensity: 100,
        }
    }
}

/// HID usage name for the keyboard page (US layout) used in button and key-remap labels.
pub fn hid_key_usage_name(usage: u8) -> String {
    let s = match usage {
        0x04 => "A", 0x05 => "B", 0x06 => "C", 0x07 => "D", 0x08 => "E", 0x09 => "F",
        0x0A => "G", 0x0B => "H", 0x0C => "I", 0x0D => "J", 0x0E => "K", 0x0F => "L",
        0x10 => "M", 0x11 => "N", 0x12 => "O", 0x13 => "P", 0x14 => "Q", 0x15 => "R",
        0x16 => "S", 0x17 => "T", 0x18 => "U", 0x19 => "V", 0x1A => "W", 0x1B => "X",
        0x1C => "Y", 0x1D => "Z",
        0x1E => "1", 0x1F => "2", 0x20 => "3", 0x21 => "4", 0x22 => "5", 0x23 => "6",
        0x24 => "7", 0x25 => "8", 0x26 => "9", 0x27 => "0",
        0x28 => "Enter", 0x29 => "Esc", 0x2A => "Backspace", 0x2B => "Tab", 0x2C => "Space",
        0x2D => "-", 0x2E => "=", 0x2F => "[", 0x30 => "]", 0x31 => "\\", 0x32 => "#",
        0x33 => ";", 0x34 => "'", 0x35 => "`", 0x36 => ",", 0x37 => ".", 0x38 => "/",
        0x39 => "Caps Lock",
        0x3A => "F1", 0x3B => "F2", 0x3C => "F3", 0x3D => "F4", 0x3E => "F5", 0x3F => "F6",
        0x40 => "F7", 0x41 => "F8", 0x42 => "F9", 0x43 => "F10", 0x44 => "F11", 0x45 => "F12",
        0x46 => "Print Screen", 0x47 => "Scroll Lock", 0x48 => "Pause", 0x49 => "Insert",
        0x4A => "Home", 0x4B => "Page Up", 0x4C => "Delete", 0x4D => "End", 0x4E => "Page Down",
        0x4F => "Right", 0x50 => "Left", 0x51 => "Down", 0x52 => "Up", 0x53 => "Num Lock",
        0x54 => "Keypad /", 0x55 => "Keypad *", 0x56 => "Keypad -", 0x57 => "Keypad +",
        0x58 => "Keypad Enter", 0x59 => "Keypad 1", 0x5A => "Keypad 2", 0x5B => "Keypad 3",
        0x5C => "Keypad 4", 0x5D => "Keypad 5", 0x5E => "Keypad 6", 0x5F => "Keypad 7",
        0x60 => "Keypad 8", 0x61 => "Keypad 9", 0x62 => "Keypad 0", 0x63 => "Keypad .",
        0x64 => "Intl \\ (ISO)", 0x65 => "Menu", 0x66 => "Power", 0x67 => "Keypad =",
        0x68 => "F13", 0x69 => "F14", 0x6A => "F15", 0x6B => "F16", 0x6C => "F17", 0x6D => "F18",
        0x6E => "F19", 0x6F => "F20", 0x70 => "F21", 0x71 => "F22", 0x72 => "F23", 0x73 => "F24",
        0x87 => "Intl Ro", 0x88 => "Intl Yen", 0x89 => "Intl Kana", 0x8A => "Intl Hangeul",
        0x8B => "Intl Hanja", 0x90 => "Lang1", 0x91 => "Lang2", 0xE0 => "Left Ctrl",
        0xE1 => "Left Shift", 0xE2 => "Left Alt", 0xE3 => "Left Win", 0xE4 => "Right Ctrl",
        0xE5 => "Right Shift", 0xE6 => "Right Alt", 0xE7 => "Right Win",
        _ => return format!("Key 0x{usage:02X}"),
    };
    s.to_string()
}

/// Consumer-page media usage name.
pub fn media_usage_name(usage: u16) -> String {
    match usage {
        0x00B5 => "Next track", 0x00B6 => "Previous track", 0x00B7 => "Stop",
        0x00CD => "Play / Pause", 0x00E2 => "Mute", 0x00E9 => "Volume up", 0x00EA => "Volume down",
        0x0183 => "Media player", 0x018A => "E-mail", 0x0192 => "Calculator", 0x0194 => "My computer",
        0x0196 => "Browser home", 0x0221 => "Browser search", 0x0223 => "Browser back",
        0x0224 => "Browser forward", 0x0225 => "Browser stop", 0x0226 => "Browser refresh",
        0x0227 => "Browser favorites", _ => return format!("Media 0x{usage:04X}"),
    }
    .to_string()
}

/// Button remap action stored in a Logitech onboard profile (4-byte binding).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ButtonAction {
    Disabled,
    MouseClick(u8),
    Key { modifiers: u8, key: u8 },
    Media(u16),
    DpiShift,
    DpiUp,
    DpiDown,
    DpiCycle,
    DpiDefault,
    NextProfile,
    PrevProfile,
    CycleProfile,
    GShift,
    TiltLeft,
    TiltRight,
    ScrollDown,
    ScrollUp,
    Raw([u8; 4]),
}

impl Default for ButtonAction {
    fn default() -> Self {
        Self::Disabled
    }
}

impl ButtonAction {
    pub fn encode(&self) -> [u8; 4] {
        match self {
            Self::Disabled => [0x80, 0x00, 0xFF, 0xFF],
            Self::MouseClick(n) => [0x80, 0x01, 0x00, (*n).clamp(1, 16)],
            Self::Key { modifiers, key } => [0x80, 0x02, *modifiers, *key],
            Self::Media(u) => [0x80, 0x03, (u >> 8) as u8, *u as u8],
            Self::DpiShift => [0x90, 0x07, 0xFF, 0xFF],
            Self::DpiUp => [0x90, 0x03, 0xFF, 0xFF],
            Self::DpiDown => [0x90, 0x04, 0xFF, 0xFF],
            Self::DpiCycle => [0x90, 0x05, 0xFF, 0xFF],
            Self::DpiDefault => [0x90, 0x06, 0xFF, 0xFF],
            Self::NextProfile => [0x90, 0x08, 0xFF, 0xFF],
            Self::PrevProfile => [0x90, 0x09, 0xFF, 0xFF],
            Self::CycleProfile => [0x90, 0x0A, 0xFF, 0xFF],
            Self::GShift => [0x90, 0x0B, 0xFF, 0xFF],
            Self::TiltLeft => [0x90, 0x01, 0xFF, 0xFF],
            Self::TiltRight => [0x90, 0x02, 0xFF, 0xFF],
            Self::ScrollDown => [0x90, 0x10, 0xFF, 0xFF],
            Self::ScrollUp => [0x90, 0x11, 0xFF, 0xFF],
            Self::Raw(b) => *b,
        }
    }

    pub fn decode(b: [u8; 4]) -> Self {
        if b[0] == 0x80 {
            return match b[1] {
                0x00 => Self::Disabled,
                0x01 => Self::MouseClick(b[3].clamp(1, 16)),
                0x02 => Self::Key { modifiers: b[2], key: b[3] },
                0x03 => Self::Media(((b[2] as u16) << 8) | b[3] as u16),
                _ => Self::Raw(b),
            };
        }
        if b[0] == 0x90 {
            return match b[1] {
                0x00 => Self::Disabled,
                0x01 => Self::TiltLeft,
                0x02 => Self::TiltRight,
                0x03 => Self::DpiUp,
                0x04 => Self::DpiDown,
                0x05 => Self::DpiCycle,
                0x06 => Self::DpiDefault,
                0x07 => Self::DpiShift,
                0x08 => Self::NextProfile,
                0x09 => Self::PrevProfile,
                0x0A => Self::CycleProfile,
                0x0B => Self::GShift,
                0x10 => Self::ScrollDown,
                0x11 => Self::ScrollUp,
                _ => Self::Raw(b),
            };
        }
        Self::Raw(b)
    }

    pub fn label(&self) -> String {
        match self {
            Self::Disabled => "Disabled".into(),
            Self::MouseClick(1) => "Left click".into(),
            Self::MouseClick(2) => "Right click".into(),
            Self::MouseClick(3) => "Middle click".into(),
            Self::MouseClick(4) => "Back".into(),
            Self::MouseClick(5) => "Forward".into(),
            Self::MouseClick(n) => format!("Mouse button {n}"),
            Self::Key { modifiers, key } => {
                let mut parts: Vec<String> = Vec::new();
                for (bit, name) in [(0x01u8, "Ctrl"), (0x02, "Shift"), (0x04, "Alt"), (0x08, "Win"), (0x10, "RCtrl"), (0x20, "RShift"), (0x40, "RAlt"), (0x80, "RWin")] {
                    if modifiers & bit != 0 {
                        parts.push(name.to_string());
                    }
                }
                parts.push(hid_key_usage_name(*key));
                parts.join(" + ")
            }
            Self::Media(u) => media_usage_name(*u),
            Self::DpiShift => "DPI shift (hold)".into(),
            Self::DpiUp => "DPI up".into(),
            Self::DpiDown => "DPI down".into(),
            Self::DpiCycle => "Cycle DPI".into(),
            Self::DpiDefault => "Default DPI".into(),
            Self::NextProfile => "Next profile".into(),
            Self::PrevProfile => "Previous profile".into(),
            Self::CycleProfile => "Cycle profile".into(),
            Self::GShift => "G-Shift (hold)".into(),
            Self::TiltLeft => "Scroll left".into(),
            Self::TiltRight => "Scroll right".into(),
            Self::ScrollDown => "Scroll down".into(),
            Self::ScrollUp => "Scroll up".into(),
            Self::Raw(b) => format!("Custom {:02X} {:02X} {:02X} {:02X}", b[0], b[1], b[2], b[3]),
        }
    }

    /// Flat list of choices shown in the button action list.
    pub fn choices() -> Vec<ButtonAction> {
        vec![
            Self::Disabled,
            Self::MouseClick(1),
            Self::MouseClick(2),
            Self::MouseClick(3),
            Self::MouseClick(4),
            Self::MouseClick(5),
            Self::DpiShift,
            Self::DpiUp,
            Self::DpiDown,
            Self::DpiCycle,
            Self::DpiDefault,
            Self::CycleProfile,
            Self::NextProfile,
            Self::PrevProfile,
            Self::GShift,
            Self::TiltLeft,
            Self::TiltRight,
            Self::ScrollUp,
            Self::ScrollDown,
            Self::Media(0x00CD),
            Self::Media(0x00B5),
            Self::Media(0x00B6),
            Self::Media(0x00E2),
            Self::Media(0x00E9),
            Self::Media(0x00EA),
        ]
    }
}

/// Logitech HID++ settings stored per device in the profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogitechSettings {
    /// Stage index used while a DPI shift button is held.
    pub dpi_shift_stage: usize,
    /// Normal-layer bindings, one per reported mouse button slot.
    pub buttons: Vec<ButtonAction>,
    /// G-Shift-layer bindings, one per reported mouse button slot.
    pub shifted_buttons: Vec<ButtonAction>,
    /// Lighting per 0x8070 zone (index 0 = DPI indicator, 1 = logo on the G502 HERO).
    pub zones: Vec<MouseZoneLighting>,
    /// Color On Click: Synapsis lights the mouse zones with `click_color` on a mouse button
    /// press and fades them back to the stored zone lighting over `click_fade_ms`. The mouse
    /// firmware has no click-triggered effect, so Synapsis reads the click itself.
    #[serde(default)]
    pub click_on: bool,
    #[serde(default = "default_click_color")]
    pub click_color: Rgb,
    #[serde(default = "default_click_fade_ms")]
    pub click_fade_ms: u32,
}

fn default_click_color() -> Rgb {
    [255, 255, 255]
}

fn default_click_fade_ms() -> u32 {
    500
}

impl Default for LogitechSettings {
    fn default() -> Self {
        Self {
            dpi_shift_stage: 0,
            buttons: Vec::new(),
            shifted_buttons: Vec::new(),
            zones: Vec::new(),
            click_on: false,
            click_color: default_click_color(),
            click_fade_ms: default_click_fade_ms(),
        }
    }
}

/// Per-key brush animation on the RedDragon keyboard page. Static is stored in the keyboard
/// (mode 20); the other modes are drawn by Synapsis and sent to the keyboard as EVision live
/// colour frames (command 0x12, RAM only) while Synapsis runs, because the keyboard's own
/// effects are whole-keyboard and use one header colour.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum RdBrushAnim {
    /// Painted colours as stored: the keyboard shows them in Custom per-key mode (mode 20).
    #[default]
    Static,
    /// Synapsis breathes the painted colours in and out.
    Breathing,
    /// Synapsis fades each painted key to black and lights it again.
    Fade,
    /// Synapsis moves a bright crest across the painted colours.
    Wave,
    /// Synapsis turns the hue of every lit painted key around the colour wheel.
    Spectrum,
}

impl RdBrushAnim {
    pub fn label(self) -> &'static str {
        match self {
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Fade => "Fade",
            Self::Wave => "Wave",
            Self::Spectrum => "Spectrum",
        }
    }

    /// True for the modes Synapsis draws itself with live colour frames.
    pub fn is_synapsis(self) -> bool {
        !matches!(self, Self::Static)
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::Static => "Keyboard: the painted colours stay steady in Custom per-key mode (mode 20). No frames are sent.",
            Self::Breathing => "Synapsis: painted colours pulse in and out.",
            Self::Fade => "Synapsis: painted keys fade to black, then light again.",
            Self::Wave => "Synapsis: a bright crest moves across the painted colours.",
            Self::Spectrum => "Synapsis: the hue of every lit key turns around the colour wheel.",
        }
    }

    /// Every brush animation mode in menu order.
    pub fn all() -> [RdBrushAnim; 5] {
        [Self::Static, Self::Breathing, Self::Fade, Self::Wave, Self::Spectrum]
    }
}

/// RedDragon EVision keyboard settings stored per device in the profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RedDragonSettings {
    /// EVision lighting mode code (1..=18, 20 = custom per-key).
    pub mode: u8,
    /// Brightness 0..=4 (5 is written back unchanged if the keyboard reports it).
    pub brightness: u8,
    /// Speed 0 (fastest) ..= 5 (slowest).
    pub speed: u8,
    /// Direction byte 0..=3, or 255 for "as the keyboard set it" (kept until changed).
    pub direction: u8,
    /// Multicolour / random colour flag (0 or 1; 255 is preserved as read).
    pub multicolor: u8,
    pub color: Rgb,
    /// 126 per-key colours, LED index row * 21 + column.
    pub keys: Vec<Rgb>,
    /// Desired 126-entry key table (3 bytes each).
    pub keys_table: Vec<[u8; 3]>,
    /// Key table read first, used as the display name of each key entry.
    pub base_keys: Vec<[u8; 3]>,
    /// Per-key brush animation: Static (keyboard, mode 20) or one Synapsis draws with live frames.
    pub brush_anim: RdBrushAnim,
    /// Synapsis animation speed 1 (slowest) ..= 5 (fastest). Whole-board firmware speed is `speed`.
    pub anim_speed: u8,
    /// Synapsis animation offset 0..=100 percent: phase lag from the left edge to the right edge.
    pub anim_offset: u8,
    /// Color On Key Press: Synapsis lights only the pressed key in `key_press_color` while it is
    /// held, then fades it back to its painted colour over `key_press_fade_ms`. The keyboard
    /// firmware has no key-press reactive effect and sends no key events. Synapsis reads key
    /// down and key up with Windows raw input (read-only) and draws the highlight with EVision
    /// live colour frames (command 0x12, RAM only) while Synapsis runs.
    #[serde(default)]
    pub key_press_on: bool,
    #[serde(default = "default_click_color")]
    pub key_press_color: Rgb,
    #[serde(default = "default_key_press_fade_ms")]
    pub key_press_fade_ms: u32,
}

fn default_key_press_fade_ms() -> u32 {
    1000
}

impl Default for RedDragonSettings {
    fn default() -> Self {
        Self {
            mode: 6,
            brightness: 2,
            speed: 3,
            direction: 0,
            multicolor: 0,
            color: [255, 0, 0],
            keys: Vec::new(),
            keys_table: Vec::new(),
            base_keys: Vec::new(),
            brush_anim: RdBrushAnim::Static,
            anim_speed: 3,
            anim_offset: 40,
            key_press_on: false,
            key_press_color: default_click_color(),
            key_press_fade_ms: default_key_press_fade_ms(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ControlBinding {
    pub id: String,
    pub label: String,
    /// Razer key ID / button slot used by the remap command. 0 = not remappable on wire.
    pub hardware_code: u8,
    pub action: MappingAction,
    pub hypershift: bool,
    pub locked: bool,
}

impl Default for ControlBinding {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            hardware_code: 0,
            action: MappingAction::Default,
            hypershift: false,
            locked: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

pub const EQ_FREQUENCIES: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
/// Live-read Game preset curve from a wired Kraken V4 (GET 0x15, 2026-12-19):
/// 31 Hz to 16 kHz = [1, 2, 1, -2, 0, 2, 3, 1, 1, -1] dB. Used as the default AudioSettings curve.
pub const EQ_GAME: [f32; 10] = [1.0, 2.0, 1.0, -2.0, 0.0, 2.0, 3.0, 1.0, 1.0, -1.0];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum EqPreset {
    Game,
    Movie,
    Music,
    Custom,
}

impl EqPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Movie => "Movie",
            Self::Music => "Music",
            Self::Custom => "Custom",
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::Game, Self::Movie, Self::Music, Self::Custom]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum MicEqMode {
    MicBoost,
    #[serde(alias = "Vocal")]
    Broadcast,
    #[serde(alias = "Flat")]
    Conference,
}

impl MicEqMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::MicBoost => "Mic boost",
            Self::Broadcast => "Broadcast",
            Self::Conference => "Conference",
        }
    }

    pub fn all() -> [Self; 3] {
        [Self::MicBoost, Self::Broadcast, Self::Conference]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HapticSource {
    SensaGames,
    AudioToHaptics,
    Off,
}

impl HapticSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::SensaGames => "Sensa HD Games",
            Self::AudioToHaptics => "Audio-to-Haptics",
            Self::Off => "Off",
        }
    }

    pub fn all() -> [HapticSource; 3] {
        [Self::SensaGames, Self::AudioToHaptics, Self::Off]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioSettings {
    pub master_volume: u8,
    pub master_muted: bool,
    pub game_chat_balance: i8,
    /// Hardware game/chat balance read from a Kraken V4 (HID 0xE5 read, 0xE4 set): 0 = full chat, 10 = middle, 20 = full game.
    pub game_chat_hw: u8,
    pub bass_boost: bool,
    pub bass_boost_level: u8,
    pub sound_normalization: bool,
    pub sound_normalization_level: u8,
    pub voice_clarity: bool,
    pub voice_clarity_level: u8,
    pub spatial_audio: bool,
    pub spatial_mode: SpatialMode,
    pub eq_preset: EqPreset,
    pub eq_bands: [f32; 10],
    pub mic_volume: u8,
    pub mic_muted: bool,
    /// Hardware headset microphone mute read from a Kraken V4 (HID 0x55 read, 0xE9 set).
    pub mic_muted_hw: bool,
    pub mic_sidetone: bool,
    pub mic_sidetone_level: u8,
    pub mic_voice_clarity: bool,
    pub mic_voice_clarity_level: u8,
    /// THX capture high-pass filter (Get/SetCaptureHighpass + Level in Hz).
    pub mic_highpass_filter: bool,
    pub mic_highpass_hz: u16,
    /// THX microphone preview toggle (Get/SetCapturePreview).
    pub mic_preview: bool,
    pub mic_ambient_noise_reduction: bool,
    pub mic_anr_level: u8,
    pub mic_sensitivity: u8,
    /// THX voice gate enable for the microphone sensitivity control (Synapse mirrors this
    /// as micSensitivity.isEnabled). Sensitivity 1..=5 maps to -60..-20 dB (10*n - 70).
    pub mic_sensitivity_enabled: bool,
    pub mic_eq_mode: MicEqMode,
    pub mic_volume_normalization: bool,
    /// THX capture normalization level in UI units 10..=100.
    pub mic_volume_normalization_level: u8,
    /// Wireless sleep timeout in minutes: 0 = off, otherwise 15..=60.
    pub wireless_timeout_min: u8,
    pub haptics_enabled: bool,
    pub haptics_intensity: u8,
    pub haptic_source: HapticSource,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 70,
            master_muted: false,
            game_chat_balance: 0,
            game_chat_hw: 10,
            bass_boost: false,
            bass_boost_level: 55,
            sound_normalization: false,
            sound_normalization_level: 55,
            voice_clarity: false,
            voice_clarity_level: 55,
            spatial_audio: true,
            spatial_mode: SpatialMode::Competitive,
            eq_preset: EqPreset::Game,
            eq_bands: EQ_GAME,
            mic_volume: 75,
            mic_muted: false,
            mic_muted_hw: false,
            mic_sidetone: false,
            mic_sidetone_level: 50,
            mic_voice_clarity: false,
            mic_voice_clarity_level: 55,
            mic_highpass_filter: false,
            mic_highpass_hz: 200,
            mic_preview: false,
            mic_ambient_noise_reduction: true,
            mic_anr_level: 80,
            mic_sensitivity: 2,
            mic_sensitivity_enabled: false,
            mic_eq_mode: MicEqMode::MicBoost,
            mic_volume_normalization: false,
            mic_volume_normalization_level: 55,
            wireless_timeout_min: 0,
            haptics_enabled: false,
            haptics_intensity: 60,
            haptic_source: HapticSource::Off,
        }
    }
}

impl AudioSettings {
    pub fn clamp(&mut self) {
        self.master_volume = self.master_volume.min(100);
        self.game_chat_balance = self.game_chat_balance.clamp(-5, 5);
        self.game_chat_hw = self.game_chat_hw.min(20);
        self.bass_boost_level = self.bass_boost_level.min(100);
        self.sound_normalization_level = self.sound_normalization_level.min(100);
        self.voice_clarity_level = self.voice_clarity_level.min(100);
        self.mic_volume = self.mic_volume.min(100);
        self.mic_sidetone_level = self.mic_sidetone_level.min(100);
        self.mic_voice_clarity_level = self.mic_voice_clarity_level.min(100);
        self.mic_highpass_hz = self.mic_highpass_hz.clamp(20, 400);
        self.mic_anr_level = self.mic_anr_level.clamp(10, 100);
        self.mic_sensitivity = self.mic_sensitivity.clamp(1, 5);
        self.mic_volume_normalization_level = self.mic_volume_normalization_level.clamp(10, 100);
        if self.wireless_timeout_min != 0 {
            self.wireless_timeout_min = self.wireless_timeout_min.clamp(15, 60);
        }
        self.haptics_intensity = self.haptics_intensity.min(100);
        for band in &mut self.eq_bands {
            *band = band.clamp(-12.0, 12.0);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceSettings {
    /// Optional user name for this device inside the profile. Empty uses the catalog name.
    #[serde(default)]
    pub display_name: String,
    pub lighting: LightingSettings,
    pub performance: PerformanceSettings,
    pub audio: AudioSettings,
    pub controls: Vec<ControlBinding>,
    /// Standard HID keyboard LED bitmap: bit 0 Num Lock, bit 1 Caps Lock, bit 2 Scroll Lock.
    #[serde(default)]
    pub keyboard_leds: u8,
    /// Logitech onboard mode: true keeps settings on the device with Synapsis closed.
    #[serde(default)]
    pub onboard_mode: bool,
    /// Active Logitech onboard profile number (1..=onboard_profiles).
    #[serde(default = "default_onboard_profile")]
    pub onboard_profile: u8,
    /// Logitech HID++ settings: buttons, DPI shift, mouse zone lighting.
    #[serde(default)]
    pub logitech: LogitechSettings,
    /// RedDragon EVision keyboard settings: lighting header, per-key colours, key table.
    #[serde(default)]
    pub reddragon: RedDragonSettings,
}

fn default_onboard_profile() -> u8 {
    1
}

impl Default for DeviceSettings {
    fn default() -> Self {
        Self {
            display_name: String::new(),
            lighting: LightingSettings::default(),
            performance: PerformanceSettings::default(),
            audio: AudioSettings::default(),
            controls: Vec::new(),
            keyboard_leds: 0,
            onboard_mode: false,
            onboard_profile: 1,
            logitech: LogitechSettings::default(),
            reddragon: RedDragonSettings::default(),
        }
    }
}

impl DeviceSettings {
    /// Name shown for the device: the saved custom name when set, else the catalog name.
    pub fn display_name<'a>(&'a self, spec: &'a DeviceSpec) -> &'a str {
        let custom = self.display_name.trim();
        if custom.is_empty() {
            &spec.name
        } else {
            custom
        }
    }

    pub fn clamp(&mut self) {
        self.lighting.brightness = self.lighting.brightness.min(100);
        self.lighting.dim_brightness = self.lighting.dim_brightness.min(100);
        self.lighting.effect.params.speed = self.lighting.effect.params.speed.clamp(0.1, 4.0);
        self.performance.clamp();
        self.audio.clamp();
        self.onboard_profile = self.onboard_profile.clamp(1, 5);
        self.logitech.dpi_shift_stage = self.logitech.dpi_shift_stage.min(4);
        self.logitech.buttons.truncate(11);
        self.logitech.shifted_buttons.truncate(11);
        self.logitech.zones.truncate(8);
        for z in &mut self.logitech.zones {
            z.period_ms = z.period_ms.clamp(100, 20_000);
            z.intensity = z.intensity.clamp(1, 100);
        }
        self.logitech.click_fade_ms = self.logitech.click_fade_ms.clamp(100, 5000);
        self.reddragon.brightness = self.reddragon.brightness.min(5);
        self.reddragon.speed = self.reddragon.speed.min(5);
        self.reddragon.anim_speed = self.reddragon.anim_speed.clamp(1, 5);
        self.reddragon.anim_offset = self.reddragon.anim_offset.min(100);
        self.reddragon.key_press_fade_ms = self.reddragon.key_press_fade_ms.clamp(100, 5000);
        if !(self.reddragon.mode == 20 || (1..=18).contains(&self.reddragon.mode)) {
            self.reddragon.mode = 6;
        }
        self.reddragon.keys.truncate(126);
        self.reddragon.keys_table.truncate(126);
        self.reddragon.base_keys.truncate(126);
    }
}

#[cfg(test)]
mod round20_tests {
    use super::*;

    #[test]
    fn brand_settings_clamp_limits() {
        let mut s = DeviceSettings::default();
        s.onboard_profile = 9;
        s.logitech.dpi_shift_stage = 9;
        s.logitech.zones = vec![MouseZoneLighting { effect: MouseZoneEffect::Cycle, color: [1, 2, 3], period_ms: 5, intensity: 0 }];
        s.logitech.buttons = vec![ButtonAction::Disabled; 20];
        s.reddragon.mode = 19;
        s.reddragon.brightness = 9;
        s.reddragon.speed = 9;
        s.reddragon.keys = vec![[1, 2, 3]; 200];
        s.clamp();
        assert_eq!(s.onboard_profile, 5);
        assert_eq!(s.logitech.dpi_shift_stage, 4);
        assert_eq!(s.logitech.buttons.len(), 11);
        assert_eq!(s.logitech.zones[0].period_ms, 100);
        assert_eq!(s.logitech.zones[0].intensity, 1);
        assert_eq!(s.reddragon.mode, 6);
        assert_eq!(s.reddragon.brightness, 5);
        assert_eq!(s.reddragon.speed, 5);
        assert_eq!(s.reddragon.keys.len(), 126);
        s.reddragon.mode = 20;
        s.clamp();
        assert_eq!(s.reddragon.mode, 20);
    }

    #[test]
    fn saved_scene_stores_strokes_as_painted_and_round_trips() {
        let mut studio = Studio::default();
        studio.paint = vec![None, Some([255, 0, 0]), None, Some([0, 255, 0]), None, None];
        let scene = SavedScene::capture("s1".into(), "Ring".into(), &studio, 9);
        assert_eq!(scene.zones, 9);
        assert_eq!(scene.paint.len(), 9);
        assert_eq!(scene.painted_count(), 2);
        assert_eq!(scene.paint[1], Some([255, 0, 0]));
        assert_eq!(scene.paint[3], Some([0, 255, 0]));
        assert_eq!(scene.paint[0], None);
        // Load into a longer live buffer: strokes must stay on the same LEDs.
        let mut live = Studio::default();
        live.paint = vec![Some([1, 1, 1]); 15];
        scene.apply_to(&mut live, 9);
        assert_eq!(live.paint, scene.paint);
        // A stale longer saved scene is resized, not shifted.
        let mut big = scene.clone();
        big.paint.push(Some([9, 9, 9]));
        let mut small = Studio::default();
        big.apply_to(&mut small, 9);
        assert_eq!(small.paint.len(), 9);
        assert_eq!(small.paint.iter().filter(|p| p.is_some()).count(), 2);
    }
}

#[cfg(test)]
mod brush_anim_tests {
    use super::*;

    #[test]
    fn reddragon_brush_defaults_and_state_without_fields_loads_as_static() {
        let d = RedDragonSettings::default();
        assert_eq!(d.brush_anim, RdBrushAnim::Static);
        assert_eq!(d.anim_speed, 3);
        assert_eq!(d.anim_offset, 40);
        // State saved before v0.9.2 has no brush animation fields: it loads as Static.
        let old: RedDragonSettings = serde_json::from_str(r#"{"mode":3,"brightness":2,"speed":5,"direction":255,"color":[92,92,186]}"#).unwrap();
        assert_eq!(old.mode, 3);
        assert_eq!(old.brush_anim, RdBrushAnim::Static);
        assert_eq!(old.anim_speed, 3);
        assert_eq!(old.anim_offset, 40);
    }

    #[test]
    fn brush_animation_settings_clamp() {
        let mut s = DeviceSettings::default();
        s.reddragon.anim_speed = 0;
        s.reddragon.anim_offset = 250;
        s.clamp();
        assert_eq!(s.reddragon.anim_speed, 1);
        assert_eq!(s.reddragon.anim_offset, 100);
        s.reddragon.anim_speed = 9;
        s.clamp();
        assert_eq!(s.reddragon.anim_speed, 5);
        s.reddragon.anim_speed = 3;
        s.reddragon.anim_offset = 40;
        s.clamp();
        assert_eq!(s.reddragon.anim_speed, 3);
        assert_eq!(s.reddragon.anim_offset, 40);
    }

    #[test]
    fn brush_animation_labels_say_who_draws_them() {
        assert!(!RdBrushAnim::Static.is_synapsis());
        assert!(RdBrushAnim::Static.tagline().starts_with("Keyboard:"));
        for a in [RdBrushAnim::Breathing, RdBrushAnim::Fade, RdBrushAnim::Wave, RdBrushAnim::Spectrum] {
            assert!(a.is_synapsis());
            assert!(a.tagline().starts_with("Synapsis:"));
        }
        assert_eq!(RdBrushAnim::all().len(), 5);
    }
}
