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

    pub fn all_quick() -> [EffectKind; 12] {
        [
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
    }
}

#[cfg(test)]
mod round20_tests {
    use super::*;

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
