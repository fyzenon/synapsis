//! Built-in Razer device catalog and capability inference.
//!
//! Hardware identifiers come from public sources: the OpenRazer hardware
//! tables (names and USB product IDs only), the Synapse 4 supported-device
//! list, and the official Kraken V4 lighting manifest. All logic here is
//! original clean-room Rust.

use std::sync::OnceLock;

use serde::Deserialize;

use super::model::{Brand, Capabilities, DeviceCategory, DeviceSpec, LayoutKind};

#[derive(Clone, Debug, Deserialize)]
pub struct CatalogEntry {
    pub pid: String,
    pub name: String,
    pub category: String,
}

const DEVICES_JSON: &str = include_str!("../../assets/devices.json");

static CATALOG: OnceLock<Vec<CatalogEntry>> = OnceLock::new();

pub fn catalog() -> &'static [CatalogEntry] {
    CATALOG.get_or_init(|| serde_json::from_str(DEVICES_JSON).unwrap_or_default())
}

pub fn catalog_count() -> usize {
    catalog().len()
}

pub fn parse_pid(s: &str) -> Option<u16> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(t, 16).ok()
}

pub fn tidy_name(name: &str) -> String {
    let mut n = name.to_string();
    for (a, b) in [
        ("_75 PCT", " 75%"),
        ("Raptor 27_165 Hz", "Raptor 27 (165 Hz)"),
        ("Basilisk V3_35K", "Basilisk V3 35K"),
        ("3_5 G", "3.5G"),
        ("_Alternate", " Alternate PID"),
        ("Hyper Speed", "HyperSpeed"),
        ("Death Stalker", "DeathStalker"),
    ] {
        n = n.replace(a, b);
    }
    n
}

pub fn find_entry(pid: u16) -> Option<&'static CatalogEntry> {
    catalog().iter().find(|e| parse_pid(&e.pid) == Some(pid))
}

fn keyboard_caps(name: &str) -> Capabilities {
    let lower = name.to_ascii_lowercase();
    let compact = lower.contains("mini") || lower.contains("60%") || lower.contains("65%");
    let tkl = lower.contains("tenkeyless") || lower.contains("tkl") || lower.contains("75%");
    let rgb = lower.contains("chroma")
        || lower.contains("huntsman")
        || lower.contains("blackwidow v")
        || lower.contains("cynosa")
        || lower.contains("ornata v")
        || lower.contains("deathstalker v2")
        || lower.contains("pro type")
        || lower.contains("tartarus")
        || lower.contains("anansi");
    let analog = lower.contains("analog") || lower.contains("huntsman v3 pro") || lower.contains("he magnetic");
    let wireless = lower.contains("hyperspeed")
        || (lower.contains("pro") && (lower.contains("blackwidow") || lower.contains("deathstalker") || lower.contains("75%")))
        || lower.contains("turret");
    let mut rates = vec![1000, 500, 125];
    if lower.contains("v3")
        || lower.contains("v4")
        || lower.contains("8k")
        || lower.contains("huntsman v3")
        || lower.contains("signature")
    {
        rates = vec![8000, 4000, 2000, 1000, 500, 125];
    } else if lower.contains("huntsman") || lower.contains("elite") || lower.contains("pro") {
        rates = vec![1000, 500, 250, 125];
    }
    let _ = compact;
    let _ = tkl;
    let onboard = if lower.contains("v3") || lower.contains("v4") || lower.contains("elite") || lower.contains("pro") || lower.contains("huntsman") || lower.contains("chroma") {
        5
    } else {
        1
    };
    Capabilities {
        lighting: rgb || lower.contains("blackwidow") || lower.contains("cynosa") || lower.contains("ornata"),
        per_key: rgb,
        zones: if rgb { 5 } else { 1 },
        dpi: false,
        polling_rates: rates,
        remap: true,
        macros: true,
        game_mode: true,
        hypershift: true,
        rapid_trigger: analog || lower.contains("huntsman v3") || lower.contains("he magnetic"),
        analog,
        onboard_profiles: onboard,
        audio: false,
        spatial_audio: false,
        haptics: false,
        microphone: false,
        battery: wireless,
        wireless,
        scroll_wheel: false,
        calibration: false,
        standard_leds: false,
        buttons: 0,
    }
}

fn mouse_caps(name: &str) -> Capabilities {
    let lower = name.to_ascii_lowercase();
    let wireless = lower.contains("wireless")
        || lower.contains("hyperspeed")
        || lower.contains("receiver")
        || lower.contains("ultimate")
        || lower.contains("pro")
        || lower.contains("atheris")
        || (lower.contains(" x ") || lower.ends_with(" x") || lower.contains("v2 x"));
    let high_poll = lower.contains("8k")
        || lower.contains("v3 pro")
        || lower.contains("v4")
        || lower.contains("signature")
        || lower.contains("v3 hyper")
        || lower.contains("v3 35")
        || lower.contains("cobra pro")
        || lower.contains("viper v2 pro")
        || lower.contains("viper v3")
        || lower.contains("deathadder v4")
        || lower.contains("basilisk v3 pro");
    let rates = if high_poll {
        vec![8000, 4000, 2000, 1000, 500, 125]
    } else {
        vec![1000, 500, 125]
    };
    let zones = if lower.contains("basilisk v3 pro") || lower.contains("basilisk v3 35k") {
        5
    } else if lower.contains("basilisk")
        || lower.contains("mamba")
        || lower.contains("naga")
        || lower.contains("lancehead")
        || lower.contains("cobra pro")
        || lower.contains("viper ultimate")
        || lower.contains("v2 pro")
    {
        3
    } else {
        2
    };
    let calibration = lower.contains("pro")
        || lower.contains("v2")
        || lower.contains("v3")
        || lower.contains("v4")
        || lower.contains("elite")
        || lower.contains("ultimate")
        || lower.contains("signature");
    let onboard = if lower.contains("pro")
        || lower.contains("v2")
        || lower.contains("v3")
        || lower.contains("v4")
        || lower.contains("elite")
        || lower.contains("ultimate")
        || lower.contains("chroma")
        || lower.contains("signature")
    {
        5
    } else {
        1
    };
    let remap = !lower.contains("abyssus 1800") && !lower.contains("abyssus 2000");
    Capabilities {
        lighting: true,
        per_key: false,
        zones,
        dpi: true,
        polling_rates: rates,
        remap,
        macros: remap,
        game_mode: false,
        hypershift: remap,
        rapid_trigger: false,
        analog: false,
        onboard_profiles: onboard,
        audio: false,
        spatial_audio: false,
        haptics: false,
        microphone: false,
        battery: wireless,
        wireless,
        scroll_wheel: !lower.contains("viper mini"),
        calibration,
        standard_leds: false,
        buttons: 0,
    }
}

fn headset_caps(name: &str) -> Capabilities {
    let lower = name.to_ascii_lowercase();
    let chroma = lower.contains("kraken")
        || lower.contains("nari")
        || lower.contains("thresher")
        || lower.contains("barracuda");
    let haptics = lower.contains("hypersense") || lower.contains("kraken v4 pro");
    let wireless = lower.contains("wireless")
        || lower.contains("pro")
        || lower.contains("v4")
        || lower.contains("hyperspeed")
        || lower.contains("nari")
        || lower.contains("barracuda")
        || lower.contains("hammerhead");
    let zones = if lower.contains("kraken v4") {
        9
    } else if lower.contains("kitty") {
        2
    } else if lower.contains("kraken 7.1") {
        1
    } else {
        3
    };
    Capabilities {
        lighting: chroma,
        per_key: false,
        zones,
        dpi: false,
        polling_rates: Vec::new(),
        remap: false,
        macros: false,
        game_mode: false,
        hypershift: false,
        rapid_trigger: false,
        analog: false,
        onboard_profiles: 1,
        audio: true,
        spatial_audio: true,
        haptics,
        microphone: true,
        battery: wireless,
        wireless,
        scroll_wheel: false,
        calibration: false,
        standard_leds: false,
        buttons: 0,
    }
}

fn pad_caps(name: &str) -> Capabilities {
    let lower = name.to_ascii_lowercase();
    let zones = if lower.contains("extended") || lower.contains("3xl") || lower.contains("3 xl") || lower.contains("strider") {
        3
    } else if lower.contains("firefly v2 pro") {
        2
    } else {
        1
    };
    Capabilities {
        lighting: true,
        zones,
        ..Capabilities::default()
    }
}

fn accessory_caps(name: &str) -> Capabilities {
    let lower = name.to_ascii_lowercase();
    let audio = lower.contains("nommo") || lower.contains("leviathan");
    Capabilities {
        lighting: true,
        zones: if lower.contains("chroma argb") || lower.contains("hdk") { 8 } else { 2 },
        audio,
        spatial_audio: false,
        microphone: lower.contains("seiren"),
        ..Capabilities::default()
    }
}

pub fn infer_capabilities(name: &str, category: DeviceCategory) -> Capabilities {
    match category {
        DeviceCategory::Keyboard | DeviceCategory::Keypad => keyboard_caps(name),
        DeviceCategory::Mouse => mouse_caps(name),
        DeviceCategory::Headset => headset_caps(name),
        DeviceCategory::Mousepad => pad_caps(name),
        DeviceCategory::Accessory | DeviceCategory::Speaker | DeviceCategory::Microphone => accessory_caps(name),
        DeviceCategory::Monitor => Capabilities {
            lighting: true,
            zones: 1,
            ..Capabilities::default()
        },
        _ => Capabilities::default(),
    }
}

pub fn layout_for(category: DeviceCategory) -> LayoutKind {
    match category {
        DeviceCategory::Keyboard => LayoutKind::Keyboard,
        DeviceCategory::Mouse => LayoutKind::Mouse,
        DeviceCategory::Headset => LayoutKind::HeadsetRing,
        DeviceCategory::Mousepad => LayoutKind::Mousepad,
        DeviceCategory::Controller => LayoutKind::Controller,
        DeviceCategory::Speaker => LayoutKind::Speaker,
        _ => LayoutKind::Generic,
    }
}

pub fn spec_from_entry(entry: &CatalogEntry) -> DeviceSpec {
    let category = DeviceCategory::from_catalog_str(&entry.category);
    let name = tidy_name(&entry.name);
    let pid = parse_pid(&entry.pid).unwrap_or(0);
    let caps = if pid == 0x056C || pid == 0x056B {
        // Facts taken from the official Kraken V4 manifest:
        // 9-LED ring, Chroma Studio supported, THX spatial audio, stereo
        // lighting layout, and no Sensa HD haptics on the base model.
        let mut caps = headset_caps(&name);
        caps.zones = 9;
        caps.haptics = false;
        caps.lighting = true;
        caps.audio = true;
        caps.spatial_audio = true;
        caps.microphone = true;
        caps.battery = true;
        caps.wireless = pid == 0x056C;
        caps
    } else {
        infer_capabilities(&name, category)
    };
    // OpenRazer per-PID facts override the name-based guesses for keyboards, keypads and
    // mice: lighting, per-key matrix, DPI, polling rates and wireless power controls.
    let mut caps = caps;
    if matches!(category, DeviceCategory::Keyboard | DeviceCategory::Keypad | DeviceCategory::Mouse) {
        if let Some(f) = crate::driver::openrazer_facts::facts(pid) {
            let keyboard_like = matches!(category, DeviceCategory::Keyboard | DeviceCategory::Keypad);
            let (rows, cols) = f.matrix.unwrap_or((0, 0));
            caps.lighting = f.lighting.is_some();
            // A one-row matrix is a zone array (for example the Ornata V3 backlight row of
            // 10 zones), not a per-key grid: it gets zone lighting with the matrix width as
            // its zone count and no per-key lighting.
            caps.per_key = keyboard_like && f.lighting.is_some() && rows > 1;
            if keyboard_like && f.lighting.is_some() && rows == 1 && cols > 0 {
                caps.zones = cols;
            }
            caps.dpi = f.dpi;
            caps.polling_rates = if f.poll.is_some() { f.poll_rates.to_vec() } else { Vec::new() };
            caps.wireless = f.idle_time;
            caps.battery = f.battery;
        }
    }
    // Razer Ornata V3 (0x02A1): a 10-zone lighting keyboard. It has no per-key lighting,
    // remapping, macros, Hypershift, game mode, rapid trigger, polling or on-board profile
    // storage in this build, so those capabilities and their tabs stay off. The board
    // answered lighting effect, brightness, firmware and serial GETs on a real Ornata V3
    // (firmware 2.2).
    if category == DeviceCategory::Keyboard && pid == 0x02A1 {
        caps.lighting = true;
        caps.per_key = false;
        caps.zones = 10;
        caps.remap = false;
        caps.macros = false;
        caps.game_mode = false;
        caps.hypershift = false;
        caps.rapid_trigger = false;
        caps.analog = false;
        caps.onboard_profiles = 0;
        caps.polling_rates = Vec::new();
        caps.dpi = false;
    }
    DeviceSpec {
        pid,
        name,
        category,
        layout: layout_for(category),
        capabilities: caps,
        catalog_source: "Built-in catalog".into(),
        brand: Brand::Razer,
        vendor_id: 0x1532,
    }
}

pub fn spec_for_pid(pid: u16) -> Option<DeviceSpec> {
    find_entry(pid).map(spec_from_entry)
}

/// A generic fallback for Razer PIDs that are not yet in the catalog.
pub fn generic_spec(pid: u16, category: DeviceCategory) -> DeviceSpec {
    let name = format!("Razer device 0x{pid:04X}");
    let caps = infer_capabilities(&name, category);
    DeviceSpec {
        pid,
        name,
        category,
        layout: layout_for(category),
        capabilities: caps,
        catalog_source: "Generic fallback profile".into(),
        brand: Brand::Razer,
        vendor_id: 0x1532,
    }
}

pub fn search(query: &str, category: Option<DeviceCategory>) -> Vec<&'static CatalogEntry> {
    let q = query.trim().to_ascii_lowercase();
    catalog()
        .iter()
        .filter(|e| {
            if let Some(cat) = category {
                if DeviceCategory::from_catalog_str(&e.category) != cat {
                    return false;
                }
            }
            if q.is_empty() {
                return true;
            }
            e.name.to_ascii_lowercase().contains(&q) || e.pid.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_broad_coverage() {
        let entries = catalog();
        assert!(entries.len() >= 280, "catalog only has {} entries", entries.len());
        let cats: std::collections::HashSet<_> = entries.iter().map(|e| e.category.as_str()).collect();
        for expected in ["Mouse", "Keyboard", "Headset", "Mousepad", "Accessory"] {
            assert!(cats.contains(expected), "missing category {expected}");
        }
    }

    #[test]
    fn pids_are_unique_and_parseable() {
        let mut seen = std::collections::HashSet::new();
        for e in catalog() {
            let pid = parse_pid(&e.pid).expect("pid parses");
            assert!(seen.insert(pid), "duplicate pid {pid:04X}");
        }
    }

    #[test]
    fn ornata_v3_capabilities_match_hardware() {
        use crate::core::model::EffectKind;
        let spec = spec_for_pid(0x02A1).expect("ornata v3 in catalog");
        assert_eq!(spec.name, "Razer Ornata V3");
        assert_eq!(spec.category, DeviceCategory::Keyboard);
        let c = &spec.capabilities;
        assert!(c.lighting);
        assert!(!c.per_key, "Ornata V3 is a 10-zone keyboard, not per-key");
        assert_eq!(c.zones, 10);
        assert!(!c.dpi && c.polling_rates.is_empty());
        assert!(!c.remap && !c.macros && !c.game_mode && !c.hypershift);
        assert_eq!(c.onboard_profiles, 0);
        assert_eq!(c.chips(), vec!["10-zone RGB".to_string()]);
        let facts = crate::driver::openrazer_facts::facts(0x02A1).expect("ornata facts");
        let l = facts.lighting.expect("ornata lighting facts");
        assert!(l.extended && l.led_id == 5 && l.tx == 0x1F);
        // The Ornata V3 firmware has no reactive, starlight or wheel effect.
        assert_eq!(
            facts.effects,
            crate::driver::openrazer_facts::FX_OFF
                | crate::driver::openrazer_facts::FX_STATIC
                | crate::driver::openrazer_facts::FX_SPECTRUM
                | crate::driver::openrazer_facts::FX_WAVE
                | crate::driver::openrazer_facts::FX_BREATH
        );
        assert_eq!(
            crate::driver::lighting_effect_choices(&spec),
            vec![EffectKind::Off, EffectKind::Static, EffectKind::Breathing, EffectKind::Spectrum, EffectKind::Wave]
        );
        assert!(!crate::driver::lighting_studio_entry_available(&spec));
        // Other zone keyboards with a one-row matrix also lose the per-key claim.
        let alt = spec_for_pid(0x028F).expect("ornata alternate pid");
        assert!(!alt.capabilities.per_key && alt.capabilities.zones == 10);
        // A per-key keyboard keeps its gains: the change is limited to one-row matrices.
        let bw = spec_for_pid(0x028D).expect("blackwidow v4 pro");
        assert!(bw.capabilities.per_key);
        assert_eq!(crate::driver::lighting_effect_choices(&bw).len(), 13);
    }

    #[test]
    fn kraken_v4_capabilities_match_manifest() {
        let spec = spec_for_pid(0x056C).expect("kraken v4 in catalog");
        assert_eq!(spec.category, DeviceCategory::Headset);
        assert_eq!(spec.layout, LayoutKind::HeadsetRing);
        assert_eq!(spec.capabilities.zones, 9);
        assert!(spec.capabilities.audio && spec.capabilities.spatial_audio && spec.capabilities.lighting);
        assert!(!spec.capabilities.haptics);
        assert_eq!(spec.mesh_zones(), 9);
    }

    #[test]
    fn huntsman_v3_is_analog_with_rapid_trigger() {
        let spec = spec_for_pid(0x02A6).expect("huntsman v3 pro");
        assert!(spec.capabilities.analog);
        assert!(spec.capabilities.rapid_trigger);
        assert_eq!(spec.layout, LayoutKind::Keyboard);
    }

    #[test]
    fn generated_names_are_tidy() {
        for e in catalog() {
            assert!(!e.name.contains('_'), "untidy catalog name: {}", e.name);
            assert!(!e.name.contains("  "), "double space: {}", e.name);
        }
    }
}
