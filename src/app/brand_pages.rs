//! Device pages for non-Razer brands (Logitech HID++ 2.0, RedDragon EVision / standard HID).
//! Every tab, section and control is driven by real capabilities from the brand backend.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, RuntimeDevice, SynapsisApp};
use crate::core::lighting::rd_brush_colour;
use crate::core::model::*;
use crate::driver::brands::*;

pub(crate) fn brand_color(brand: Brand) -> Color32 {
    match brand {
        Brand::Razer => accent(),
        Brand::Logitech => cyan(),
        Brand::RedDragon => magenta(),
    }
}

pub(crate) fn cap_chips(caps: &Capabilities) -> Vec<(&'static str, Color32)> {
    let mut v = Vec::new();
    if caps.dpi {
        v.push(("DPI", accent()));
    }
    if !caps.polling_rates.is_empty() {
        v.push(("REPORT RATE", cyan()));
    }
    if caps.lighting {
        v.push(("LIGHTING", magenta()));
    }
    if caps.per_key {
        v.push(("PER-KEY", magenta()));
    }
    if caps.remap {
        v.push(("BUTTON REMAP", purple()));
    }
    if caps.hypershift {
        v.push(("G-SHIFT", purple()));
    }
    if caps.battery {
        v.push(("BATTERY", accent()));
    }
    if caps.standard_leds {
        v.push(("KEYBOARD LEDS", cyan()));
    }
    if caps.buttons > 0 && !caps.remap {
        v.push(("BUTTONS", purple()));
    }
    if caps.wireless {
        v.push(("WIRELESS", amber()));
    }
    if caps.onboard_profiles > 0 {
        v.push(("ONBOARD MEMORY", accent()));
    }
    v
}

fn rgb_hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn rgb32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Non-Razer device detail page.
pub fn detail_ui(app: &mut SynapsisApp, ui: &mut egui::Ui, dev: &RuntimeDevice) {
    let key = dev.key.clone();
    let spec = dev.spec.clone();
    let display_name = app.data.device_display_name(&key, &spec);
    let brand = spec.brand;
    let conn = dev.connection_label();
    let mut back = false;
    ui.horizontal(|ui| {
        if secondary_button(ui, "<- Back").on_hover_text("Return to the device list.").clicked() {
            back = true;
        }
        ui.add_space(6.0);
        ui.vertical(|ui| {
            let cat = spec.category.label().to_ascii_uppercase();
            ui.label(RichText::new(format!("DEVICES / {cat}")).size(10.0).strong().color(accent()));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&display_name).size(24.0).strong().color(ink()));
                let bl = brand.label().to_ascii_uppercase();
                badge(ui, bl.as_str(), brand_color(brand));
                badge(ui, spec.category.tag(), cyan());
            });
            ui.label(body(format!("{} · {} · {}", spec.pid_label(), brand.backend_label(), spec.catalog_source)));
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        status_dot(ui, true, &conn);
        ui.label(note(ui, "Only settings that this connected device really supports are shown. Changes apply automatically."));
    });
    if back {
        app.device_detail = false;
        return;
    }

    let tabs = super::visible_tabs_for_runtime(dev);
    if !tabs.contains(&app.device_tab) {
        app.device_tab = tabs.first().copied().unwrap_or(DeviceDetailTab::Info);
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for tab in &tabs {
            let selected = app.device_tab == *tab;
            let label_text = tab.label().to_ascii_uppercase();
            let btn = egui::Button::new(RichText::new(label_text).size(11.5).strong().color(if selected { on_accent() } else { text_dim() }))
                .fill(if selected { accent() } else { Color32::TRANSPARENT })
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(110.0, 28.0));
            let tip = format!("Open the {} page for {}.", tab.label(), display_name);
            if ui.add(btn).on_hover_text(tip).clicked() && !selected {
                app.device_tab = *tab;
            }
        }
    });
    ui.add_space(10.0);

    match (brand, app.device_tab) {
        (Brand::Logitech, DeviceDetailTab::Lighting) => logitech_lighting(app, ui, &key, &spec),
        (Brand::Logitech, DeviceDetailTab::Performance) => logitech_performance(app, ui, &key, &spec),
        (Brand::Logitech, DeviceDetailTab::Controls) => logitech_controls(app, ui, &key, &spec),
        (Brand::RedDragon, DeviceDetailTab::Lighting) => reddragon_lighting(app, ui, &key, &spec),
        (Brand::RedDragon, DeviceDetailTab::Controls) => reddragon_controls(app, ui, &key, &spec),
        (_, DeviceDetailTab::Indicators) => indicators_tab(app, ui, &key, &spec),
        _ => info_tab_brand(ui, dev),
    }
}

fn section_card(ui: &mut egui::Ui, heading: &str, help: &str, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(surface())
        .stroke(Stroke::new(1.0_f32, border_soft()))
        .corner_radius(CornerRadius::same(soft_radius()))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, heading, help);
            ui.add_space(8.0);
            add(ui);
        });
}

fn pill_choice(ui: &mut egui::Ui, text: &str, selected: bool, tip: &str) -> bool {
    let btn = egui::Button::new(
        RichText::new(text)
            .size(12.5)
            .strong()
            .color(if selected { on_accent() } else { text_dim() }),
    )
    .fill(if selected { accent() } else { surface_2() })
    .stroke(if selected { Stroke::NONE } else { Stroke::new(1.0_f32, border()) })
    .corner_radius(14)
    .min_size(egui::vec2(0.0, 28.0));
    ui.add(btn).on_hover_text(tip).clicked()
}

fn logitech_zones_from_profile(ld: &LogitechDevice, prof: &LogitechProfile) -> Vec<MouseZoneLighting> {
    let mut zones = Vec::new();
    for (zi, z) in ld.lighting_zones.iter().enumerate() {
        let block = if z.location == 2 || zi == 1 { prof.led_blocks.first() } else { prof.led_blocks.get(1) };
        let fallback = block.map(|b| parse_led_block(b)).unwrap_or_default();
        zones.push(z.current.clone().unwrap_or(fallback));
    }
    zones
}

fn load_logitech_profile_into_settings(s: &mut DeviceSettings, ld: &LogitechDevice, prof: &LogitechProfile) {
    s.onboard_profile = prof.number;
    s.onboard_mode = true;
    let stages: Vec<u32> = prof.dpi_slots.iter().copied().filter(|d| *d > 0).collect();
    if !stages.is_empty() {
        let before_default = prof.dpi_slots.iter().take(prof.default_dpi_index).filter(|d| **d > 0).count();
        let before_shift = prof.dpi_slots.iter().take(prof.shift_dpi_index).filter(|d| **d > 0).count();
        s.performance.dpi_stages = stages.clone();
        s.performance.active_dpi_stage = before_default.min(stages.len() - 1);
        s.logitech.dpi_shift_stage = before_shift.min(stages.len() - 1);
    }
    if prof.report_rate_hz > 0 {
        s.performance.polling_rate = prof.report_rate_hz;
    }
    if !prof.buttons.is_empty() {
        s.logitech.buttons = prof.buttons.iter().take(11).copied().collect();
    }
    if ld.has_gshift && !prof.shifted_buttons.is_empty() {
        s.logitech.shifted_buttons = prof.shifted_buttons.iter().take(11).copied().collect();
    }
    if !ld.lighting_zones.is_empty() && !prof.led_blocks.is_empty() {
        s.logitech.zones = logitech_zones_from_profile(ld, prof);
    }
}

fn zone_title(location: u16, index: u8) -> String {
    match location {
        1 => "DPI indicator (primary)".into(),
        2 => "Logo".into(),
        _ => format!("Zone {}", index + 1),
    }
}

// ---------------------------------------------------------------------------
// Brand colour sync (mouse + keyboard)
// ---------------------------------------------------------------------------

fn render_brand_sync_card(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let devs = app.listed_devices();
    let has_mouse = devs.iter().any(|d| {
        d.spec.brand == Brand::Logitech
            && d.spec.capabilities.lighting
            && d.brand_data.as_ref().and_then(|b| b.logitech.as_ref()).map(|l| !l.lighting_zones.is_empty()).unwrap_or(false)
    });
    let has_kb = devs.iter().any(|d| {
        d.spec.brand == Brand::RedDragon
            && d.spec.capabilities.lighting
            && d.brand_data.as_ref().and_then(|b| b.reddragon.as_ref()).map(|r| r.evision).unwrap_or(false)
    });
    if !(has_mouse && has_kb) {
        return;
    }
    let mut enabled = app.data.settings.sync_brand_color;
    let mut color = app.data.settings.sync_color;
    let mut apply = false;
    section_card(
        ui,
        "Mouse + keyboard colour sync",
        "Beyond vendor parity: one solid colour for the Logitech mouse lighting zones and the RedDragon keyboard lighting. The colour picker writes to both devices live; turn the switch off to edit each device separately.",
        |ui| {
            if ui.checkbox(&mut enabled, "Use one solid colour on both devices").changed() {
                apply = enabled;
            }
            ui.horizontal(|ui| {
                ui.label(label("COLOUR"));
                if ui.color_edit_button_srgb(&mut color).changed() {
                    apply = enabled;
                }
                ui.label(body(rgb_hex(color)));
            });
            ui.label(note(ui, "Setting this changes the mouse zones to Solid and the keyboard to Normally on with the same RGB value."));
        },
    );
    ui.add_space(10.0);
    if enabled != app.data.settings.sync_brand_color || color != app.data.settings.sync_color {
        app.data.settings.sync_brand_color = enabled;
        app.data.settings.sync_color = color;
        app.dirty();
    }
    if apply {
        for d in devs {
            if d.spec.brand == Brand::Logitech && d.spec.capabilities.lighting {
                let mut s = app.data.settings_for_device_ref(&d.key, &d.spec);
                if s.logitech.zones.is_empty() {
                    let ld = d.brand_data.as_ref().and_then(|b| b.logitech.clone());
                    if let Some(ld) = ld {
                        s.logitech.zones = ld.lighting_zones.iter().map(|z| z.current.clone().unwrap_or_default()).collect();
                    }
                }
                for z in &mut s.logitech.zones {
                    z.effect = MouseZoneEffect::Static;
                    z.color = color;
                }
                if !s.logitech.zones.is_empty() {
                    let slot = app.data.settings_for_device(&d.key, &d.spec);
                    *slot = s;
                }
            } else if d.spec.brand == Brand::RedDragon && d.spec.capabilities.lighting {
                let mut s = app.data.settings_for_device_ref(&d.key, &d.spec);
                if !s.reddragon.keys.is_empty() {
                    s.reddragon.mode = 6;
                    s.reddragon.color = color;
                    let slot = app.data.settings_for_device(&d.key, &d.spec);
                    *slot = s;
                }
            }
        }
        app.dirty();
    }
}

// ---------------------------------------------------------------------------
// Logitech lighting (0x8070)
// ---------------------------------------------------------------------------

fn logitech_lighting(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let ld = app.device(key).and_then(|d| d.brand_data.as_ref()).and_then(|b| b.logitech.clone());
    let Some(ld) = ld else {
        ui.label(body("This device did not answer the Logitech HID++ probe."));
        return;
    };
    if ld.lighting_zones.is_empty() {
        ui.label(body("Colors and effects are not available on this device."));
        return;
    }
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut changed = false;
    if s.logitech.zones.len() < ld.lighting_zones.len() {
        for z in &ld.lighting_zones {
            if s.logitech.zones.get(z.index as usize).is_none() {
                s.logitech.zones.push(z.current.clone().unwrap_or_default());
                changed = true;
            }
        }
    }
    section_card(
        ui,
        "Lighting",
        "Logitech COLOR_LED_EFFECTS 0x8070. Each zone uses the firmware effect IDs the mouse reports (Off, Solid, Breathing, Cycle). Changes go to live RAM at once and, in Onboard mode, to the matching LED block in the active onboard profile.",
        |ui| {
            for z in &ld.lighting_zones {
                let zi = z.index as usize;
                if zi >= s.logitech.zones.len() {
                    continue;
                }
                ui.push_id(("logi_light_zone", zi), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label(zone_title(z.location, z.index).to_ascii_uppercase()));
                        badge(ui, &format!("ZONE {}", zi + 1), cyan());
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                        for eff in MouseZoneEffect::all() {
                            if !z.effects.contains(&eff.id()) {
                                continue;
                            }
                            let selected = s.logitech.zones[zi].effect == eff;
                            if pill_choice(ui, eff.label(), selected, &format!("Set {} to {}. Uses effect ID 0x{:04X} and reads the zone back.", zone_title(z.location, z.index), eff.label(), eff.id())) && !selected {
                                s.logitech.zones[zi].effect = eff;
                                changed = true;
                            }
                        }
                    });
                    let eff = s.logitech.zones[zi].effect;
                    match eff {
                        MouseZoneEffect::Off => {
                            ui.label(note(ui, "Lighting off on this zone."));
                        }
                        MouseZoneEffect::Static => {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(label("COLOUR"));
                                if ui.color_edit_button_srgb(&mut s.logitech.zones[zi].color).changed() {
                                    changed = true;
                                }
                                ui.label(body(rgb_hex(s.logitech.zones[zi].color)));
                            });
                        }
                        MouseZoneEffect::Breathing => {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(label("COLOUR"));
                                if ui.color_edit_button_srgb(&mut s.logitech.zones[zi].color).changed() {
                                    changed = true;
                                }
                                ui.label(body(rgb_hex(s.logitech.zones[zi].color)));
                            });
                            ui.horizontal(|ui| {
                                ui.label(label("PERIOD"));
                                let mut period = s.logitech.zones[zi].period_ms as u32;
                                if ui.add(egui::Slider::new(&mut period, 1000..=20000).suffix(" ms")).changed() {
                                    s.logitech.zones[zi].period_ms = period as u16;
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(label("INTENSITY"));
                                let mut intensity = s.logitech.zones[zi].intensity as u32;
                                if ui.add(egui::Slider::new(&mut intensity, 1..=100).suffix(" %")).changed() {
                                    s.logitech.zones[zi].intensity = intensity as u8;
                                    changed = true;
                                }
                            });
                        }
                        MouseZoneEffect::Cycle => {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(label("CYCLE PERIOD"));
                                let mut period = s.logitech.zones[zi].period_ms as u32;
                                if ui.add(egui::Slider::new(&mut period, 500..=20000).suffix(" ms")).changed() {
                                    s.logitech.zones[zi].period_ms = period as u16;
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(label("INTENSITY"));
                                let mut intensity = s.logitech.zones[zi].intensity as u32;
                                if ui.add(egui::Slider::new(&mut intensity, 1..=100).suffix(" %")).changed() {
                                    s.logitech.zones[zi].intensity = intensity as u8;
                                    changed = true;
                                }
                            });
                        }
                    }
                    if zi + 1 < ld.lighting_zones.len() {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }
                });
            }
        },
    );
    ui.add_space(6.0);
    ui.label(note(
        ui,
        "Zone 1 is the DPI indicator and zone 2 is the logo on the G502 HERO. In Onboard mode Synapsis writes both 11-byte LED blocks into the active onboard profile and also applies the live effect; in Software mode it applies the live effect only.",
    ));
    ui.add_space(10.0);

    let click_zones = crate::driver::mouse_click::click_zones(&ld.lighting_zones, &s.logitech.zones);
    let click_available = !click_zones.is_empty();
    let click_on = s.logitech.click_on;
    section_card(
        ui,
        "Color On Click",
        "Chroma-Studio-style click effect: a mouse click lights the mouse zones in the chosen colour and fades back. Firmware check on the real G502 HERO (HID++ 2.0, COLOR_LED_EFFECTS 0x8070): two zones, each lists four effects only: Off (0x0000), Solid (0x0001), Breathing (0x000A) and Cycle (0x0003); RGB_EFFECTS 0x8071 is not present and the mouse sends no click events over HID++. Synapsis reads mouse button down and up with the system raw input listener (Windows raw input on Windows, read-only evdev on Linux) (read-only; it never blocks, suppresses or injects input), sets the zones that list a Solid effect to the click colour over HID++ 0x8070 live RAM (no onboard profile write), then fades the colour back to the stored zone lighting and restores the stored effect with read-back. It keeps working while the window is hidden in the tray.",
        |ui| {
            if !click_available {
                ui.label(note(ui, "This mouse reports no lighting zone with a Solid effect, so Color On Click is not available on this device."));
                return;
            }
            let mut on = click_on;
            if razer_toggle(ui, &mut on, "Color On Click") {
                s.logitech.click_on = on;
                changed = true;
            }
            if on {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(label("COLOUR"));
                    if ui.color_edit_button_srgb(&mut s.logitech.click_color).changed() {
                        changed = true;
                    }
                    ui.label(body(rgb_hex(s.logitech.click_color)));
                });
                ui.horizontal(|ui| {
                    ui.label(label("FADE TIME"));
                    let mut ms = s.logitech.click_fade_ms.clamp(100, 5000);
                    if ui.add(egui::Slider::new(&mut ms, 100..=5000).suffix(" ms")).changed() {
                        s.logitech.click_fade_ms = ms;
                        changed = true;
                    }
                    ui.label(note(ui, "The zones light on a mouse button press and fade back to the stored zone lighting over this time."));
                });
                ui.add_space(4.0);
                ui.label(note(ui, "Handler: Synapsis (software), not the mouse firmware. Synapsis reads mouse button down and up with the system raw input listener (Windows raw input on Windows, read-only evdev on Linux) (read-only, never blocks or injects) and writes the zones with HID++ 0x8070; the mouse firmware only applies the Solid colour it is sent. Any of the five mouse buttons starts the effect."));
                if let Some(reason) = app.live_write_disable_reason(key, spec) {
                    ui.label(note(ui, &format!("Synapsis is not streaming now: {reason}")));
                } else if app.raw_input_running() {
                    ui.label(note(ui, &format!(
                        "Synapsis raw input: listening for mouse button down and up (read-only). Clicks lit: {}; {} fade frame(s) written; the stored zone lighting is restored with read-back after each fade. Live zones: {}.",
                        app.mouse_click.clicks(),
                        app.mouse_click.frames_sent(),
                        click_zones.len()
                    )));
                    if !app.mouse_click.worker_alive() {
                        ui.label(note(ui, "Color On Click worker: NOT RUNNING. Clicks will not light the mouse until the worker restarts; Synapsis retries on the next update, or turn the switch off and on. The mouse keeps its stored lighting."));
                    }
                } else if let Some(err) = app.raw_input_error() {
                    ui.label(note(ui, &format!("Raw input listener did not start: {err}")));
                } else {
                    ui.label(note(ui, "Synapsis raw input: starting the read-only listener."));
                }
            } else {
                ui.label(note(ui, "Off. The mouse keeps its stored zone lighting; Synapsis reads no mouse button events."));
            }
        },
    );
    ui.add_space(10.0);
    if changed {
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }
    render_brand_sync_card(app, ui);
}

// ---------------------------------------------------------------------------
// Logitech performance: DPI, DPI shift, report rate, onboard profiles
// ---------------------------------------------------------------------------

fn logitech_performance(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let caps = spec.capabilities.clone();
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut changed = false;
    let ld = app
        .device(key)
        .and_then(|d| d.brand_data.as_ref())
        .and_then(|b| b.logitech.clone());
    let (dpi_min, dpi_max, dpi_step) = match &ld {
        Some(l) if l.dpi_min >= 50 && l.dpi_max > l.dpi_min => {
            (l.dpi_min, l.dpi_max, if l.dpi_step > 0 { l.dpi_step } else { 50 })
        }
        _ => (100, 32_000, 50),
    };
    let dpi_max = dpi_max.min(25_600);
    let onboard_usable = ld.as_ref().map(|l| l.onboard_usable).unwrap_or(false);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        if caps.dpi {
            badge(ui, "DPI", accent());
        }
        if !caps.polling_rates.is_empty() {
            badge(ui, "REPORT RATE", cyan());
        }
        if caps.onboard_profiles > 0 && onboard_usable {
            badge(ui, "ONBOARD MEMORY", accent());
        }
        if caps.remap {
            badge(ui, "BUTTONS", purple());
        }
        ui.label(note(ui, "Changes apply live to the mouse and are read back. Only settings this device reports are shown."));
    });
    ui.add_space(8.0);

    if caps.dpi {
        section_card(
            ui,
            "DPI",
            "ADJUSTABLE_DPI 0x2201 and the 0x8100 onboard profile. The slider snaps to the step read from the mouse. Up to 5 stages. Each change writes the active profile in Onboard mode (or sends one setSensorDpi in Software mode) and reads the live DPI back.",
            |ui| {
                if s.performance.dpi_stages.is_empty() {
                    s.performance.dpi_stages.push(ld.as_ref().and_then(|l| l.dpi).unwrap_or(1600));
                    s.performance.active_dpi_stage = 0;
                    changed = true;
                }
                if dpi_stage_editor(
                    ui,
                    &mut s.performance.dpi_stages,
                    &mut s.performance.active_dpi_stage,
                    dpi_min,
                    dpi_max,
                    dpi_step,
                    5,
                    true,
                ) {
                    changed = true;
                }
                let max_stage = s.performance.dpi_stages.len().saturating_sub(1).min(4);
                if s.logitech.dpi_shift_stage > max_stage {
                    s.logitech.dpi_shift_stage = max_stage;
                    changed = true;
                }
                ui.add_space(4.0);
                ui.label(note(
                    ui,
                    &format!(
                        "Device limits from getSensorDpiList: {dpi_min}–{dpi_max} DPI, slider step {dpi_step} DPI. Up to 5 saved stages; the active stage's DPI is the live value."
                    ),
                ));
            },
        );
        ui.add_space(10.0);
    }

    if caps.dpi && onboard_usable && s.performance.dpi_stages.len() > 1 {
        section_card(
            ui,
            "DPI shift",
            "Sniper / G6 hold stage stored in profile byte 2. Pick the stage the mouse uses while the button bound to DPI shift (action 0x07) is held.",
            |ui| {
                let stages = s.performance.dpi_stages.clone();
                ui.add_enabled_ui(s.onboard_mode, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                        for (i, dpi) in stages.iter().enumerate() {
                            let selected = s.logitech.dpi_shift_stage == i;
                            if pill_choice(ui, &format!("Stage {} · {dpi} DPI", i + 1), selected, &format!("Hold DPI shift to use stage {} ({dpi} DPI). Written to the active onboard profile.", i + 1)) && !selected {
                                s.logitech.dpi_shift_stage = i.min(4);
                                changed = true;
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(note(ui, "Works in Onboard mode. Bind a button slot to \"DPI shift (hold)\" on the Controls tab. G HUB uses stage 1 (1200 DPI) on the Sniper button."));
            },
        );
        ui.add_space(10.0);
    }

    if !caps.polling_rates.is_empty() {
        section_card(
            ui,
            "Report rate",
            "Report period in milliseconds over HID++ 0x8060. In Onboard mode the rate is stored in the active onboard profile; in Software mode one setReportRate is sent and read back.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    for hz in &caps.polling_rates {
                        let selected = s.performance.polling_rate == *hz;
                        if pill_choice(ui, &format!("{hz} Hz"), selected, &format!("Set the report rate to {hz} Hz.")) && !selected {
                            s.performance.polling_rate = *hz;
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);
                let rates: Vec<String> = caps.polling_rates.iter().map(|h| format!("{h} Hz")).collect();
                ui.label(note(ui, &format!("Active rate: {} Hz. Device lists: {}.", s.performance.polling_rate, rates.join(", "))));
            },
        );
        ui.add_space(10.0);
    }

    let mut enable_profile: Option<u8> = None;
    let mut disable_profile: Option<u8> = None;
    let mut rename_profile: Option<(u8, String)> = None;
    let ld_for_dir = ld.clone().unwrap_or_default();
    if caps.onboard_profiles > 0 && onboard_usable {
        let ld_ref = ld.clone().unwrap_or_default();
        section_card(
            ui,
            "Onboard memory",
            "HID++ 0x8100 onboard profiles. Onboard mode writes the DPI stages, active stage, DPI-shift stage, report rate, both button layers and both LED blocks into the selected profile, verifies CRC and read-back, selects it and switches the mouse to onboard mode. Software mode returns the mouse to live settings from Synapsis.",
            |ui| {
                ui.label(note(ui, &format!("This mouse reports {} onboard profiles. Profiles and buttons stay on the mouse when Synapsis is closed.", caps.onboard_profiles)));
                ui.add_space(8.0);
                ui.label(label("MODE"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    if pill_choice(ui, "Software mode", !s.onboard_mode, "Software mode: the mouse follows live settings from Synapsis while it runs. Button remaps and profile lighting are not written; the live DPI, report rate and lighting controls still work.") && s.onboard_mode {
                        s.onboard_mode = false;
                        changed = true;
                    }
                    if pill_choice(ui, "Onboard mode", s.onboard_mode, "Onboard mode: Synapsis writes the current settings into the selected profile, makes it active and switches the mouse to onboard mode. Settings stay on the mouse with Synapsis closed.") && !s.onboard_mode {
                        s.onboard_mode = true;
                        changed = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(label("PROFILES"));
                for p in &ld_ref.onboard_data {
                    ui.push_id(("logi_prof", p.number), |ui| {
                        let selected = s.onboard_profile == p.number;
                        let usable = p.enabled && p.valid_crc;
                        Frame::new().fill(surface_2()).stroke(Stroke::new(1.0_f32, border_soft())).corner_radius(CornerRadius::same(5)).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                let selected = s.onboard_profile == p.number;
                                let active_on_device = ld_ref.current_profile == p.number && ld_ref.onboard_mode == 1;
                                let usable = p.enabled && p.valid_crc;
                                let label_txt = format!("Profile {}", p.number);
                                let tip = if usable {
                                    format!("Select onboard profile {} and load its stored settings into the controls. Sends the profile to the mouse and makes it current in Onboard mode.", p.number)
                                } else if !p.enabled {
                                    format!("Profile {} is initialized in the directory but disabled. Enable it to use it on the mouse.", p.number)
                                } else {
                                    format!("Profile {} has no valid data (CRC check failed).", p.number)
                                };
                                ui.add_enabled_ui(usable, |ui| {
                                    if pill_choice(ui, &label_txt, selected, &tip) && !selected {
                                        load_logitech_profile_into_settings(&mut s, &ld_ref, p);
                                        changed = true;
                                    }
                                });
                                if active_on_device {
                                    badge(ui, "ACTIVE ON MOUSE", accent());
                                }
                                if !p.enabled && p.sector != 0 && p.valid_crc {
                                    if ui.small_button("Enable").on_hover_text(format!("Enable profile {} in the onboard directory (sector 0). Synapsis writes the directory entry, fixes the CRC and reads it back.", p.number)).clicked() {
                                        enable_profile = Some(p.number);
                                    }
                                } else if p.enabled && !active_on_device && s.onboard_mode && p.number != s.onboard_profile {
                                    if ui.small_button("Disable").on_hover_text(format!("Disable profile {} in the onboard directory. The profile data stays in its sector.", p.number)).clicked() {
                                        disable_profile = Some(p.number);
                                    }
                                }
                            });
                            let dpi_txt = if p.enabled && p.valid_crc {
                                let d: Vec<String> = p.dpi_slots.iter().filter(|d| **d > 0).map(|d| d.to_string()).collect();
                                format!("{} DPI ({}) · {} Hz", d.join(" / "), if p.name.is_empty() { "unnamed" } else { p.name.as_str() }, p.report_rate_hz)
                            } else if !p.enabled {
                                "disabled in the directory".into()
                            } else {
                                "CRC check failed; profile data hidden".into()
                            };
                            ui.label(note(ui, &dpi_txt));
                            if s.onboard_profile == p.number && p.enabled && p.valid_crc {
                                let name_id = ui.make_persistent_id(("logi_prof_name_buf", key, p.number));
                                let mut name_buf: String = ui.data_mut(|d| d.get_temp_mut_or(name_id, p.name.clone()).clone());
                                ui.horizontal(|ui| {
                                    ui.label(label("NAME"));
                                    let resp = ui
                                        .add(egui::TextEdit::singleline(&mut name_buf).desired_width(200.0).char_limit(23).hint_text("Profile name"))
                                        .on_hover_text("Type a name (up to 23 characters) and press Enter or click elsewhere. Writes the UTF-16LE name into this profile sector, fixes the CRC and reads it back.");
                                    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if (resp.lost_focus() || enter) && name_buf.trim() != p.name {
                                        rename_profile = Some((p.number, name_buf.trim().to_string()));
                                    }
                                });
                                ui.data_mut(|d| d.insert_temp(name_id, name_buf));
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "SELECTED", accent());
                    ui.label(body(format!(
                        "Profile {} of {} · {}",
                        s.onboard_profile.clamp(1, caps.onboard_profiles),
                        caps.onboard_profiles,
                        if s.onboard_mode { "onboard mode (settings stay on the mouse)" } else { "software mode (live settings)" }
                    )));
                });
                if let Some((k, ok, msg)) = &app.onboard_status {
                    if k == key {
                        ui.add_space(6.0);
                        ui.label(RichText::new(msg).size(12.0).color(if *ok { accent() } else { amber() }));
                    }
                }
                ui.add_space(4.0);
                ui.label(note(ui, "Switching to another enabled profile sends its stored settings to the controls and makes it current. Buttons and lighting are written only in Onboard mode."));
            },
        );
        ui.add_space(10.0);
    }

    if !caps.dpi && caps.polling_rates.is_empty() && !(caps.onboard_profiles > 0 && onboard_usable) {
        ui.label(body("This Logitech device did not report DPI, report rate or usable onboard profile features."));
    }
    if caps.onboard_profiles > 0 && !onboard_usable {
        ui.add_space(6.0);
        ui.label(note(ui, "The mouse reports onboard profile slots over HID++ 0x8100, but the profile memory did not pass a read-only CRC check, so onboard mode is hidden. Open Logitech G HUB once to initialize the onboard profiles, then rescan."));
    }

    if changed {
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }

    if let Some((n, new_name)) = rename_profile {
        if let Some(reason) = app.live_write_disable_reason(key, spec) {
            app.onboard_status = Some((key.to_string(), false, reason.clone()));
            app.err(reason);
        } else if let Some(path) = app.device(key).and_then(|d| d.interface_path()).map(|p| p.to_string()) {
            match logitech_rename_profile(&path, &ld_for_dir, n, &new_name) {
                Ok(msg) => {
                    if let Some(d) = app.device_mut(key) {
                        if let Some(bd) = d.brand_data.as_mut() {
                            if let Some(l) = bd.logitech.as_mut() {
                                if let Some(p) = l.onboard_data.iter_mut().find(|p| p.number == n) {
                                    p.name = new_name.clone();
                                }
                            }
                        }
                    }
                    let name_id = ui.make_persistent_id(("logi_prof_name_buf", key, n));
                    ui.data_mut(|d| d.insert_temp(name_id, new_name.clone()));
                    app.onboard_status = Some((key.to_string(), true, msg.clone()));
                    app.engine.log(crate::driver::LogLevel::Info, format!("{}: {msg}", spec.name));
                    app.dirty();
                }
                Err(e) => {
                    app.onboard_status = Some((key.to_string(), false, e.clone()));
                    app.err(format!("{}: {e}", spec.name));
                }
            }
        }
    }

    if let Some(n) = enable_profile.or(disable_profile) {
        let enable = enable_profile.is_some();
        if let Some(reason) = app.live_write_disable_reason(key, spec) {
            app.onboard_status = Some((key.to_string(), false, reason.clone()));
            app.err(reason);
        } else if let Some(path) = app.device(key).and_then(|d| d.interface_path()).map(|p| p.to_string()) {
            let res = if enable {
                logitech_enable_profile(&path, &ld_for_dir, n, true)
            } else {
                logitech_enable_profile(&path, &ld_for_dir, n, false)
            };
            match res {
                Ok(msg) => {
                    if let Some(d) = app.device_mut(key) {
                        if let Some(bd) = d.brand_data.as_mut() {
                            if let Some(l) = bd.logitech.as_mut() {
                                if let Some(p) = l.onboard_data.iter_mut().find(|p| p.number == n) {
                                    p.enabled = enable;
                                }
                            }
                        }
                    }
                    app.onboard_status = Some((key.to_string(), true, msg.clone()));
                    app.engine.log(crate::driver::LogLevel::Info, format!("{}: {msg}", spec.name));
                    app.dirty();
                }
                Err(e) => {
                    app.onboard_status = Some((key.to_string(), false, e.clone()));
                    app.err(format!("{}: {e}", spec.name));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Logitech button remaps (0x8100 profile button layers)
// ---------------------------------------------------------------------------

fn g502_slot_name(slot: usize, is_g502: bool) -> String {
    if is_g502 {
        const NAMES: [&str; 11] = [
            "Left click",
            "Right click",
            "Middle click",
            "Back (G5)",
            "Forward (G4)",
            "Sniper / DPI shift (G6)",
            "G7",
            "G8",
            "G9",
            "Wheel tilt right",
            "Wheel tilt left",
        ];
        if let Some(n) = NAMES.get(slot) {
            return n.to_string();
        }
    }
    format!("Button {}", slot + 1)
}

fn key_usage_choices() -> Vec<u8> {
    let mut v: Vec<u8> = Vec::new();
    v.extend(0x04u8..=0x2C); // letters, digits, punctuation, Enter, Esc, Backspace, Tab, Space
    v.extend(0x2D..=0x38);
    v.push(0x39);
    v.extend(0x3A..=0x45); // F1-F12
    v.extend(0x46..=0x52); // nav + arrows
    v.extend(0x53..=0x63); // keypad
    v.extend(0x68..=0x73); // F13-F24
    v
}

fn action_choice_label(a: ButtonAction) -> String {
    match a {
        ButtonAction::Key { .. } => "Keyboard key...".into(),
        other => other.label(),
    }
}

fn logitech_controls(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let ld = app.device(key).and_then(|d| d.brand_data.as_ref()).and_then(|b| b.logitech.clone());
    let Some(ld) = ld else {
        ui.label(body("This device did not answer the Logitech HID++ probe."));
        return;
    };
    if !ld.onboard_usable || ld.button_count == 0 {
        ui.label(body("Button remaps need usable 0x8100 onboard profiles on this device."));
        return;
    }
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut changed = false;
    let slots = ld.button_count.min(11) as usize;
    if s.logitech.buttons.len() < slots {
        let from_prof = ld.onboard_data.iter().find(|p| p.valid_crc && p.enabled).map(|p| p.buttons.clone()).unwrap_or_default();
        s.logitech.buttons = from_prof.into_iter().take(slots).collect();
        while s.logitech.buttons.len() < slots {
            s.logitech.buttons.push(ButtonAction::Disabled);
        }
        changed = true;
    }
    if ld.has_gshift && s.logitech.shifted_buttons.len() < slots {
        let from_prof = ld.onboard_data.iter().find(|p| p.valid_crc && p.enabled).map(|p| p.shifted_buttons.clone()).unwrap_or_default();
        s.logitech.shifted_buttons = from_prof.into_iter().take(slots).collect();
        while s.logitech.shifted_buttons.len() < slots {
            s.logitech.shifted_buttons.push(ButtonAction::Disabled);
        }
        changed = true;
    }
    let is_g502 = spec.name.to_ascii_lowercase().contains("g502");

    let layer_id = ui.make_persistent_id(("logitech_gshift_layer", key));
    let mut gshift_layer = ui.data_mut(|d| *d.get_temp_mut_or(layer_id, false));
    if !ld.has_gshift {
        gshift_layer = false;
    }
    let editable = s.onboard_mode;

    section_card(
        ui,
        "Buttons",
        "Logitech 0x8100 onboard profile button layers (11 slots x 4-byte bindings, normal at byte 32 and G-Shift at byte 96). Each change rewrites the active onboard profile, fixes the CRC and reads the profile back.",
        |ui| {
            if !editable {
                ui.label(RichText::new("Button remaps are saved in the onboard profile. Turn Onboard mode ON on the Performance tab to edit and apply them. The current stored bindings are shown below.").size(12.0).color(amber()));
                ui.add_space(6.0);
            }
            if ld.has_gshift {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    if pill_choice(ui, "Normal layer", !gshift_layer, "Edit the bindings used in normal use.") && gshift_layer {
                        gshift_layer = false;
                    }
                    if pill_choice(ui, "G-Shift layer", gshift_layer, "Edit the bindings used while a button bound to G-Shift is held.") && !gshift_layer {
                        gshift_layer = true;
                    }
                });
                ui.add_space(6.0);
            }
            ui.add_enabled_ui(editable, |ui| {
                for slot in 0..slots {
                    ui.push_id(("logi_btn", slot), |ui| {
                        ui.horizontal(|ui| {
                            ui.set_min_height(30.0);
                            ui.add_sized([190.0, 20.0], egui::Label::new(body(g502_slot_name(slot, is_g502))));
                            let current = if gshift_layer {
                                s.logitech.shifted_buttons.get(slot).copied().unwrap_or_default()
                            } else {
                                s.logitech.buttons.get(slot).copied().unwrap_or_default()
                            };
                            let mut next = current;
                            egui::ComboBox::from_id_salt(("logi_btn_combo", slot, gshift_layer))
                                .selected_text(RichText::new(if matches!(current, ButtonAction::Key { .. }) { current.label() } else { action_choice_label(current) }).size(12.0).color(ink()))
                                .width(270.0)
                                .show_ui(ui, |ui| {
                                    let choices = ButtonAction::choices();
                                    if matches!(current, ButtonAction::Key { .. }) {
                                        if ui.selectable_label(true, format!("Keyboard key: {}", current.label())).clicked() {
                                            next = current;
                                        }
                                    } else if matches!(current, ButtonAction::Raw(_)) && !choices.contains(&current) {
                                        if ui.selectable_label(true, current.label()).clicked() {
                                            next = current;
                                        }
                                    }
                                    for c in choices {
                                        let sel = c == current;
                                        if ui.selectable_label(sel, action_choice_label(c)).clicked() {
                                            next = c;
                                        }
                                    }
                                    if ui.selectable_label(matches!(current, ButtonAction::Key { .. }), "Keyboard key...").clicked() {
                                        next = ButtonAction::Key { modifiers: 0, key: 0x04 };
                                    }
                                });
                            if next != current {
                                if gshift_layer {
                                    if let Some(v) = s.logitech.shifted_buttons.get_mut(slot) {
                                        *v = next;
                                    }
                                } else if let Some(v) = s.logitech.buttons.get_mut(slot) {
                                    *v = next;
                                }
                                changed = true;
                            }
                        });
                        if let Some(ButtonAction::Key { modifiers, key: usage }) = if gshift_layer {
                            s.logitech.shifted_buttons.get(slot).copied()
                        } else {
                            s.logitech.buttons.get(slot).copied()
                        } {
                            let mut mods = modifiers;
                            let mut key_code = usage;
                            let mut key_changed = false;
                            let mut next_action = ButtonAction::Key { modifiers, key: usage };
                            ui.horizontal(|ui| {
                                ui.add_space(196.0);
                                ui.label(label("KEY"));
                                egui::ComboBox::from_id_salt(("logi_btn_key", slot, gshift_layer))
                                    .selected_text(RichText::new(hid_key_usage_name(key_code)).size(12.0).color(ink()))
                                    .width(150.0)
                                    .height(280.0)
                                    .show_ui(ui, |ui| {
                                        for u in key_usage_choices() {
                                            if ui.selectable_label(u == key_code, hid_key_usage_name(u)).clicked() && u != key_code {
                                                key_code = u;
                                                key_changed = true;
                                            }
                                        }
                                    });
                                for (bit, name) in [(0x01u8, "Ctrl"), (0x02, "Shift"), (0x04, "Alt"), (0x08, "Win")] {
                                    let mut on = mods & bit != 0;
                                    if ui.checkbox(&mut on, name).changed() {
                                        if on {
                                            mods |= bit;
                                        } else {
                                            mods &= !bit;
                                        }
                                        key_changed = true;
                                    }
                                }
                            });
                            if key_changed {
                                next_action = ButtonAction::Key { modifiers: mods, key: key_code };
                            }
                            if key_changed {
                                if gshift_layer {
                                    if let Some(v) = s.logitech.shifted_buttons.get_mut(slot) {
                                        *v = next_action;
                                    }
                                } else if let Some(v) = s.logitech.buttons.get_mut(slot) {
                                    *v = next_action;
                                }
                                changed = true;
                            }
                        }
                        ui.add_space(2.0);
                    });
                }
            });
            ui.add_space(4.0);
            ui.label(note(ui, "Normal profile assignments from G HUB are: G6 = DPI shift (hold), G9 = cycle profile, tilt right/left = scroll right/left. G7 and G8 are unassigned in the onboard profile. G-Shift buttons only act while a G-Shift hold button is pressed."));
            ui.label(note(ui, "Physical button presses cannot be generated by software, so the profile bytes are verified by writing and reading back the mouse profile. Press each remapped button by hand to confirm its action."));
            ui.label(note(ui, "G HUB software-mode button remaps and macros need a software input hook. Synapsis does not run one, so host-mode remaps and G HUB macros are not available; the onboard bindings above are stored on the mouse."));
        },
    );
    ui.data_mut(|d| d.insert_temp(layer_id, gshift_layer));

    if changed {
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }
}

// ---------------------------------------------------------------------------
// RedDragon lighting + per-key colours (EVision)
// ---------------------------------------------------------------------------

/// One key on the full-size ANSI board drawn by the per-key editor, in key units (1u = one
/// letter key). `led` is the EVision LED slot (row * 21 + column) that lights this key.
#[derive(Clone, Copy)]
struct RdKey {
    led: u8,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Short label drawn on the key cap.
    label: &'static str,
    /// Full name shown in the tooltip.
    name: &'static str,
}

/// Brush stroke state for the per-key editor: true from press to release, with the last
/// pointer position so a fast drag paints every key it passes over.
#[derive(Clone, Copy, Default)]
struct RdStroke {
    active: bool,
    last: Option<egui::Pos2>,
}

/// Board size in key units: 15u main block + gap + 3u nav cluster + gap + 4u numpad.
const RD_BOARD_W: f32 = 22.5;
/// Canvas height in key units: six 1u rows and a small bottom margin.
const RD_BOARD_H: f32 = 6.65;
/// EVision LED slots (row * 21 + column) that have no key on a 104-key full-size ANSI board.
/// They are not drawn and not listed anywhere: the page shows only real keys at their real
/// places. The keyboard's 126-colour buffer still holds all 126 slots.
#[cfg(test)]
const RD_UNUSED_LEDS: [u8; 22] = [13, 17, 18, 19, 20, 75, 77, 78, 79, 83, 85, 96, 98, 100, 112, 114, 115, 116, 117, 118, 122, 125];

fn rd_push(v: &mut Vec<RdKey>, led: u8, x: f32, y: f32, w: f32, h: f32, label: &'static str, name: &'static str) {
    v.push(RdKey { led, x, y, w, h, label, name });
}

/// Full-size ANSI keyboard layout (104 keys) with the EVision LED slot of each key.
/// LED slots are row * 21 + column: row 0 is Esc (0), F1..F12 (1..12), Print Screen (13+1 = 14),
/// Scroll Lock (15) and Pause (16). Every row below follows the same map, so the F-row starts
/// at F1 on LED 1, not Esc + one.
fn rd_key_layout() -> Vec<RdKey> {
    let mut v = Vec::with_capacity(104);
    // Row 0: F-row and the three system keys.
    rd_push(&mut v, 0, 0.0, 0.0, 1.0, 1.0, "Esc", "Esc");
    let f: [&'static str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
    for (i, name) in f.iter().enumerate() {
        let x = 2.0 + i as f32 + if i >= 4 { 0.5 } else { 0.0 } + if i >= 8 { 0.5 } else { 0.0 };
        rd_push(&mut v, 1 + i as u8, x, 0.0, 1.0, 1.0, name, name);
    }
    rd_push(&mut v, 14, 15.25, 0.0, 1.0, 1.0, "PrtSc", "Print Screen");
    rd_push(&mut v, 15, 16.25, 0.0, 1.0, 1.0, "ScrLk", "Scroll Lock");
    rd_push(&mut v, 16, 17.25, 0.0, 1.0, 1.0, "Pause", "Pause");
    // Row 1: number row, nav cluster, numpad top row.
    let r1 = 1.5;
    rd_push(&mut v, 21, 0.0, r1, 1.0, 1.0, "`", "`");
    let n: [&'static str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    for (i, name) in n.iter().enumerate() {
        rd_push(&mut v, 22 + i as u8, 1.0 + i as f32, r1, 1.0, 1.0, name, name);
    }
    rd_push(&mut v, 32, 11.0, r1, 1.0, 1.0, "-", "-");
    rd_push(&mut v, 33, 12.0, r1, 1.0, 1.0, "=", "=");
    rd_push(&mut v, 34, 13.0, r1, 2.0, 1.0, "Backspace", "Backspace");
    rd_push(&mut v, 35, 15.25, r1, 1.0, 1.0, "Ins", "Insert");
    rd_push(&mut v, 36, 16.25, r1, 1.0, 1.0, "Home", "Home");
    rd_push(&mut v, 37, 17.25, r1, 1.0, 1.0, "PgUp", "Page Up");
    rd_push(&mut v, 38, 18.5, r1, 1.0, 1.0, "NumLk", "Num Lock");
    rd_push(&mut v, 39, 19.5, r1, 1.0, 1.0, "/", "Keypad /");
    rd_push(&mut v, 40, 20.5, r1, 1.0, 1.0, "*", "Keypad *");
    rd_push(&mut v, 41, 21.5, r1, 1.0, 1.0, "-", "Keypad -");
    // Row 2: QWERTY row, nav cluster, numpad 7-9 and the tall plus key.
    let r2 = 2.5;
    rd_push(&mut v, 42, 0.0, r2, 1.5, 1.0, "Tab", "Tab");
    let q: [&'static str; 10] = ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"];
    for (i, name) in q.iter().enumerate() {
        rd_push(&mut v, 43 + i as u8, 1.5 + i as f32, r2, 1.0, 1.0, name, name);
    }
    rd_push(&mut v, 53, 11.5, r2, 1.0, 1.0, "[", "[");
    rd_push(&mut v, 54, 12.5, r2, 1.0, 1.0, "]", "]");
    rd_push(&mut v, 55, 13.5, r2, 1.5, 1.0, "\\", "\\");
    rd_push(&mut v, 56, 15.25, r2, 1.0, 1.0, "Del", "Delete");
    rd_push(&mut v, 57, 16.25, r2, 1.0, 1.0, "End", "End");
    rd_push(&mut v, 58, 17.25, r2, 1.0, 1.0, "PgDn", "Page Down");
    rd_push(&mut v, 59, 18.5, r2, 1.0, 1.0, "7", "Keypad 7");
    rd_push(&mut v, 60, 19.5, r2, 1.0, 1.0, "8", "Keypad 8");
    rd_push(&mut v, 61, 20.5, r2, 1.0, 1.0, "9", "Keypad 9");
    rd_push(&mut v, 62, 21.5, 2.5, 1.0, 2.0, "+", "Keypad +");
    // Row 3: home row and numpad 4-6.
    let r3 = 3.5;
    rd_push(&mut v, 63, 0.0, r3, 1.75, 1.0, "Caps", "Caps Lock");
    let a: [&'static str; 9] = ["A", "S", "D", "F", "G", "H", "J", "K", "L"];
    for (i, name) in a.iter().enumerate() {
        rd_push(&mut v, 64 + i as u8, 1.75 + i as f32, r3, 1.0, 1.0, name, name);
    }
    rd_push(&mut v, 73, 10.75, r3, 1.0, 1.0, ";", ";");
    rd_push(&mut v, 74, 11.75, r3, 1.0, 1.0, "'", "'");
    rd_push(&mut v, 76, 12.75, r3, 2.25, 1.0, "Enter", "Enter");
    rd_push(&mut v, 80, 18.5, r3, 1.0, 1.0, "4", "Keypad 4");
    rd_push(&mut v, 81, 19.5, r3, 1.0, 1.0, "5", "Keypad 5");
    rd_push(&mut v, 82, 20.5, r3, 1.0, 1.0, "6", "Keypad 6");
    rd_push(&mut v, 104, 21.5, 4.5, 1.0, 2.0, "Enter", "Keypad Enter");
    // Row 4: Shift row, up arrow, numpad 1-3.
    let r4 = 4.5;
    rd_push(&mut v, 84, 0.0, r4, 2.25, 1.0, "Shift", "Left Shift");
    let z: [&'static str; 10] = ["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"];
    for (i, name) in z.iter().enumerate() {
        rd_push(&mut v, 86 + i as u8, 2.25 + i as f32, r4, 1.0, 1.0, name, name);
    }
    rd_push(&mut v, 97, 12.25, r4, 2.75, 1.0, "Shift", "Right Shift");
    rd_push(&mut v, 99, 16.25, r4, 1.0, 1.0, "Up", "Up arrow");
    rd_push(&mut v, 101, 18.5, r4, 1.0, 1.0, "1", "Keypad 1");
    rd_push(&mut v, 102, 19.5, r4, 1.0, 1.0, "2", "Keypad 2");
    rd_push(&mut v, 103, 20.5, r4, 1.0, 1.0, "3", "Keypad 3");
    // Row 5: bottom row, arrows and numpad 0 / decimal.
    let r5 = 5.5;
    rd_push(&mut v, 105, 0.0, r5, 1.25, 1.0, "Ctrl", "Left Ctrl");
    rd_push(&mut v, 106, 1.25, r5, 1.25, 1.0, "Win", "Left Win");
    rd_push(&mut v, 107, 2.5, r5, 1.25, 1.0, "Alt", "Left Alt");
    rd_push(&mut v, 108, 3.75, r5, 6.25, 1.0, "Space", "Space");
    rd_push(&mut v, 109, 10.0, r5, 1.25, 1.0, "Alt", "Right Alt");
    rd_push(&mut v, 110, 11.25, r5, 1.25, 1.0, "Fn", "Fn");
    rd_push(&mut v, 111, 12.5, r5, 1.25, 1.0, "Menu", "Menu");
    rd_push(&mut v, 113, 13.75, r5, 1.25, 1.0, "Ctrl", "Right Ctrl");
    rd_push(&mut v, 119, 15.25, r5, 1.0, 1.0, "Left", "Left arrow");
    rd_push(&mut v, 120, 16.25, r5, 1.0, 1.0, "Down", "Down arrow");
    rd_push(&mut v, 121, 17.25, r5, 1.0, 1.0, "Right", "Right arrow");
    rd_push(&mut v, 123, 18.5, r5, 2.0, 1.0, "0", "Keypad 0");
    rd_push(&mut v, 124, 20.5, r5, 1.0, 1.0, ".", "Keypad .");
    v
}

/// LED slots touched by a pointer path from `from` to `to` in board units. The path is sampled
/// every 0.2u so a fast drag across several keys paints every key it passes over; a single
/// point paints the one key under it.
fn rd_segment_leds(from: (f32, f32), to: (f32, f32)) -> Vec<u8> {
    let keys = rd_key_layout();
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let steps = (((dx * dx + dy * dy).sqrt() / 0.2).ceil() as usize).clamp(1, 500);
    let mut out: Vec<u8> = Vec::new();
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = from.0 + dx * t;
        let py = from.1 + dy * t;
        for k in &keys {
            if px >= k.x && px <= k.x + k.w && py >= k.y && py <= k.y + k.h {
                if !out.contains(&k.led) {
                    out.push(k.led);
                }
                break;
            }
        }
    }
    out
}

/// Horizontal position (0 left edge .. 1 right edge) of each EVision LED slot for the
/// Synapsis brush animation. Slots without a key stay at 0 and are never painted or streamed.
fn rd_led_positions(keys: &[RdKey]) -> Vec<f32> {
    let mut pos = vec![0.0f32; EVISION_LED_COUNT];
    for k in keys {
        pos[k.led as usize] = ((k.x + k.w * 0.5) / RD_BOARD_W).clamp(0.0, 1.0);
    }
    pos
}

/// EVision key-table entry of a named key (the code the key sends). Used to find which
/// live-colour entry (key-table index) lights the LED of that key during an animation.
fn rd_key_table_code(name: &str) -> Option<[u8; 3]> {
    let usage = match name {
        "Esc" => 0x29,
        "`" => 0x35,
        "Tab" => 0x2B,
        "Caps Lock" => 0x39,
        "Space" => 0x2C,
        "Backspace" => 0x2A,
        "Enter" => 0x28,
        "Menu" => 0x65,
        "Print Screen" => 0x46,
        "Scroll Lock" => 0x47,
        "Pause" => 0x48,
        "-" => 0x2D,
        "=" => 0x2E,
        "[" => 0x2F,
        "]" => 0x30,
        "\\" => 0x31,
        ";" => 0x33,
        "'" => 0x34,
        "," => 0x36,
        "." => 0x37,
        "/" => 0x38,
        "Insert" => 0x49,
        "Home" => 0x4A,
        "Page Up" => 0x4B,
        "Delete" => 0x4C,
        "End" => 0x4D,
        "Page Down" => 0x4E,
        "Left arrow" => 0x50,
        "Down arrow" => 0x51,
        "Up arrow" => 0x52,
        "Right arrow" => 0x4F,
        "Num Lock" => 0x53,
        "Keypad /" => 0x54,
        "Keypad *" => 0x55,
        "Keypad -" => 0x56,
        "Keypad +" => 0x57,
        "Keypad Enter" => 0x58,
        "Keypad 0" => 0x62,
        "Keypad ." => 0x63,
        "Left Ctrl" => return Some([0x02, 0x01, 0x01]),
        "Left Shift" => return Some([0x02, 0x01, 0x02]),
        "Left Alt" => return Some([0x02, 0x01, 0x04]),
        "Left Win" => return Some([0x02, 0x01, 0x08]),
        "Right Ctrl" => return Some([0x02, 0x01, 0x10]),
        "Right Shift" => return Some([0x02, 0x01, 0x20]),
        "Right Alt" => return Some([0x02, 0x01, 0x40]),
        "Fn" => return Some([0x05, 0x02, 0x02]),
        other => {
            let b = other.as_bytes();
            if b.len() == 1 && b[0].is_ascii_uppercase() {
                0x04 + (b[0] - b'A')
            } else if b.len() == 1 && (b'1'..=b'9').contains(&b[0]) {
                0x1E + (b[0] - b'1')
            } else if other == "0" {
                0x27
            } else if let Some(n) = other.strip_prefix('F').and_then(|d| d.parse::<u8>().ok()).filter(|n| (1..=12).contains(n)) {
                0x3A + n - 1
            } else if let Some(n) = other.strip_prefix("Keypad ").and_then(|d| d.parse::<u8>().ok()).filter(|n| (1..=9).contains(n)) {
                0x59 + n - 1
            } else {
                return None;
            }
        }
    };
    Some([0x02, 0x02, usage])
}

/// Scan code (PS/2 set 1 make code, E0 prefix, E1 prefix) of a named key on the layout. The Fn
/// key is handled inside the keyboard and sends no key event, so it has no scan code.
fn rd_scan_for_key(name: &str) -> Option<(u16, bool, bool)> {
    let s = match name {
        "Esc" => (0x01, false),
        "F1" => (0x3B, false), "F2" => (0x3C, false), "F3" => (0x3D, false), "F4" => (0x3E, false),
        "F5" => (0x3F, false), "F6" => (0x40, false), "F7" => (0x41, false), "F8" => (0x42, false),
        "F9" => (0x43, false), "F10" => (0x44, false), "F11" => (0x57, false), "F12" => (0x58, false),
        "Print Screen" => (0x37, true), "Scroll Lock" => (0x46, false),
        "Pause" => return Some((0x1D, false, true)),
        "`" => (0x29, false),
        "1" => (0x02, false), "2" => (0x03, false), "3" => (0x04, false), "4" => (0x05, false),
        "5" => (0x06, false), "6" => (0x07, false), "7" => (0x08, false), "8" => (0x09, false),
        "9" => (0x0A, false), "0" => (0x0B, false), "-" => (0x0C, false), "=" => (0x0D, false),
        "Backspace" => (0x0E, false), "Insert" => (0x52, true), "Home" => (0x47, true), "Page Up" => (0x49, true),
        "Num Lock" => (0x45, false), "Keypad /" => (0x35, true), "Keypad *" => (0x37, false), "Keypad -" => (0x4A, false),
        "Tab" => (0x0F, false),
        "Q" => (0x10, false), "W" => (0x11, false), "E" => (0x12, false), "R" => (0x13, false), "T" => (0x14, false),
        "Y" => (0x15, false), "U" => (0x16, false), "I" => (0x17, false), "O" => (0x18, false), "P" => (0x19, false),
        "[" => (0x1A, false), "]" => (0x1B, false), "\\" => (0x2B, false),
        "Delete" => (0x53, true), "End" => (0x4F, true), "Page Down" => (0x51, true),
        "Keypad 7" => (0x47, false), "Keypad 8" => (0x48, false), "Keypad 9" => (0x49, false), "Keypad +" => (0x4E, false),
        "Caps Lock" => (0x3A, false),
        "A" => (0x1E, false), "S" => (0x1F, false), "D" => (0x20, false), "F" => (0x21, false), "G" => (0x22, false),
        "H" => (0x23, false), "J" => (0x24, false), "K" => (0x25, false), "L" => (0x26, false),
        ";" => (0x27, false), "'" => (0x28, false), "Enter" => (0x1C, false),
        "Keypad 4" => (0x4B, false), "Keypad 5" => (0x4C, false), "Keypad 6" => (0x4D, false),
        "Keypad Enter" => (0x1C, true),
        "Left Shift" => (0x2A, false),
        "Z" => (0x2C, false), "X" => (0x2D, false), "C" => (0x2E, false), "V" => (0x2F, false), "B" => (0x30, false),
        "N" => (0x31, false), "M" => (0x32, false), "," => (0x33, false), "." => (0x34, false), "/" => (0x35, false),
        "Right Shift" => (0x36, false), "Up arrow" => (0x48, true),
        "Keypad 1" => (0x4F, false), "Keypad 2" => (0x50, false), "Keypad 3" => (0x51, false),
        "Left Ctrl" => (0x1D, false), "Left Win" => (0x5B, true), "Left Alt" => (0x38, false), "Space" => (0x39, false),
        "Right Alt" => (0x38, true), "Menu" => (0x5D, true), "Right Ctrl" => (0x1D, true),
        "Left arrow" => (0x4B, true), "Down arrow" => (0x50, true), "Right arrow" => (0x4D, true),
        "Keypad 0" => (0x52, false), "Keypad ." => (0x53, false),
        _ => return None,
    };
    Some((s.0, s.1, false))
}

/// Scan-code -> live colour entry map for Color On Key Press: for every live entry that
/// lights a layout key, the key's scan code maps to that live entry. Media entries, empty
/// table slots and the Fn key (no key event) are not mapped.
pub(crate) fn rd_press_scan_map(table: &[[u8; 3]]) -> Vec<crate::driver::rd_live::PressScanEntry> {
    let keys = rd_key_layout();
    let (live_to_led, _) = rd_live_map(table);
    let mut out = Vec::new();
    for (live, &led) in live_to_led.iter().enumerate() {
        if led == 255 {
            continue;
        }
        let Some(k) = keys.iter().find(|k| k.led == led) else { continue };
        let Some(scan) = rd_scan_for_key(k.name) else { continue };
        out.push(crate::driver::rd_live::PressScanEntry { scan, live: live as u8, label: k.label });
    }
    out
}

/// Live-colour map for Synapsis-rendered per-key animation. `table` is the 128-entry EVision
/// key table (entries 0xC0..0x240): live entry i lights the key whose code is entry i. Returns
/// (live_to_led, led_pos): for each live entry the flash LED slot (row * 21 + col) of that key,
/// or 255 when the entry is not a keyboard key (media codes, unused matrix entries); and each
/// LED's horizontal position 0..1 across the board.
pub(crate) fn rd_live_map(table: &[[u8; 3]]) -> (Vec<u8>, Vec<f32>) {
    let keys = rd_key_layout();
    let led_pos = rd_led_positions(&keys);
    let by_code: Vec<([u8; 3], u8)> = keys.iter().filter_map(|k| rd_key_table_code(k.name).map(|c| (c, k.led))).collect();
    let live_to_led = table
        .iter()
        .map(|e| by_code.iter().find(|(c, _)| c == e).map(|(_, led)| *led).unwrap_or(255))
        .collect();
    (live_to_led, led_pos)
}

fn rd_mode_name(code: u8) -> &'static str {
    REDDRAGON_MODES.iter().find(|(m, _)| *m == code).map(|(_, n)| *n).unwrap_or("unknown mode")
}

/// Label colour with enough contrast against the key's LED colour.
fn rd_key_text_colour(c: Rgb) -> Color32 {
    let luma = (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0;
    if luma > 0.6 {
        Color32::from_rgb(18, 20, 24)
    } else if c[0] as u16 + c[1] as u16 + c[2] as u16 > 30 {
        Color32::from_rgb(240, 242, 246)
    } else {
        Color32::from_rgb(176, 182, 194)
    }
}

fn rd_draw_key_label(painter: &egui::Painter, rect: egui::Rect, text: &str, fill: Rgb, unit: f32) {
    let chars = text.chars().count();
    let size = if chars <= 1 {
        (unit * 0.40).clamp(11.0, 19.0)
    } else if chars <= 2 {
        (unit * 0.30).clamp(9.0, 14.0)
    } else if chars <= 4 {
        (unit * 0.27).clamp(8.5, 12.5)
    } else {
        (unit * 0.24).clamp(8.0, 11.5)
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(size),
        rd_key_text_colour(fill),
    );
}

fn reddragon_lighting(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let rd = app.device(key).and_then(|d| d.brand_data.as_ref()).and_then(|b| b.reddragon.clone());
    let Some(rd) = rd else {
        ui.label(body("This RedDragon keyboard did not answer the EVision vendor protocol."));
        return;
    };
    if !rd.evision {
        ui.label(body("Lighting controls need the EVision vendor interface."));
        return;
    }
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut changed = false;
    let mode = s.reddragon.mode;
    if s.reddragon.keys.len() != EVISION_LED_COUNT {
        s.reddragon.keys = rd.keys.clone();
        changed = true;
    }
    if s.reddragon.keys_table.len() != EVISION_LED_COUNT {
        s.reddragon.keys_table = rd.keys_table.clone();
        changed = true;
    }
    if s.reddragon.base_keys.len() != EVISION_LED_COUNT {
        s.reddragon.base_keys = rd.keys_table.clone();
        changed = true;
    }
    let uses_color = !matches!(mode, 4 | 11 | 18 | 20);
    let uses_speed = !matches!(mode, 6 | 16 | 18 | 20);
    let uses_direction = !matches!(mode, 6 | 20);
    let uses_multicolor = !matches!(mode, 6 | 20);

    section_card(
        ui,
        "Lighting effect",
        "RedDragon EVision 64-byte vendor reports (command 0x04, report area FF1C). Header bytes at offset 0: mode, brightness, speed, direction, multicolour flag, R, G, B. Changes are written between begin/end commands and the header is read back.",
        |ui| {
            ui.label(label("EFFECT"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                for (code, name) in REDDRAGON_MODES {
                    let selected = mode == *code;
                    let tip = format!("Mode {code}: {name}. Sends lighting mode code {code} to the keyboard.");
                    if pill_choice(ui, name, selected, &tip) && !selected {
                        s.reddragon.mode = *code;
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(note(ui, "Mode names come from the installed RedDragon language file. Mode 20 uses the 126 per-key colours below."));
            ui.add_space(8.0);

            ui.label(label("BRIGHTNESS"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                for (val, txt) in [(0u8, "Off"), (1, "25%"), (2, "50%"), (3, "75%"), (4, "100%")] {
                    let selected = s.reddragon.brightness == val;
                    if pill_choice(ui, txt, selected, &format!("Set keyboard brightness to {txt} (byte value {val}).")) && !selected {
                        s.reddragon.brightness = val;
                        changed = true;
                    }
                }
            });
            if s.reddragon.brightness > 4 {
                ui.label(note(ui, &format!("The keyboard reported brightness {} (kept until a brightness button is clicked).", s.reddragon.brightness)));
            }
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                if uses_color {
                    ui.label(label("COLOUR"));
                    if ui.color_edit_button_srgb(&mut s.reddragon.color).changed() {
                        changed = true;
                    }
                    ui.label(body(rgb_hex(s.reddragon.color)));
                } else {
                    ui.label(note(ui, "This effect does not use the header colour."));
                }
            });
            if uses_speed {
                ui.horizontal(|ui| {
                    ui.label(label("SPEED"));
                    let mut speed = s.reddragon.speed.min(5) as u32;
                    if ui.add(egui::Slider::new(&mut speed, 0..=5)).changed() {
                        s.reddragon.speed = speed as u8;
                        changed = true;
                    }
                    ui.label(note(ui, if speed == 0 { "Fastest (0)" } else if speed == 5 { "Slowest (5)" } else { "0 = fastest, 5 = slowest" }));
                });
            }
            if uses_direction {
                ui.horizontal_wrapped(|ui| {
                    ui.label(label("DIRECTION"));
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    for dir in 0u8..=3 {
                        let selected = s.reddragon.direction == dir;
                        if pill_choice(ui, &format!("{dir}"), selected, &format!("Set direction byte to {dir}. The meaning of the direction depends on the effect.")) && !selected {
                            s.reddragon.direction = dir;
                            changed = true;
                        }
                    }
                    if s.reddragon.direction > 3 {
                        ui.label(note(ui, &format!("Keyboard reports direction {} (kept until a direction button is clicked).", s.reddragon.direction)));
                    }
                });
            }
            if uses_multicolor {
                ui.add_space(4.0);
                let mut multi = s.reddragon.multicolor != 0;
                if ui.checkbox(&mut multi, "Multicolour / random colour flag").on_hover_text("Sets the multicolour flag byte (offset 4) to 1 or 0. Some effects ignore it.").changed() {
                    s.reddragon.multicolor = if multi { 1 } else { 0 };
                    changed = true;
                }
                if s.reddragon.multicolor > 1 {
                    ui.label(note(ui, &format!("Keyboard reports multicolour flag {} (kept until the box is clicked).", s.reddragon.multicolor)));
                }
            }
            ui.add_space(4.0);
            ui.label(note(ui, &format!("Header read at scan: mode {}, brightness {}, speed {}, direction {}, flag {}, RGB {}.", rd.mode, rd.brightness, rd.speed, rd.direction, rd.multicolor, rgb_hex(rd.color))));
        },
    );
    ui.add_space(10.0);

    let brush_id = ui.make_persistent_id(("rd_brush", key));
    let mut brush: Rgb = ui.data_mut(|d| *d.get_temp_mut_or(brush_id, s.reddragon.color));
    let mut fill_action: Option<&'static str> = None;
    let mut resend_mode20 = false;
    section_card(
        ui,
        "Per-key colours",
        "378 bytes at command 0x10/0x11 (126 LEDs, index = row * 21 + column). Keys sit on the real 104-key full-size ANSI board at their real sizes, each writing its EVision LED slot (Esc 0, F1–F12 1–12, Print Screen 14, Scroll Lock 15, Pause 16, and so on). Only the changed 54-byte packets are sent, then all 126 colours are read back. Brush animation: the keyboard itself only stores static per-key colours (mode 20); Breathing, Fade, Wave and Spectrum are drawn by Synapsis and sent as EVision live colour frames (command 0x12, RAM only, 128 entries) at 25 fps.",
        |ui| {
            ui.horizontal(|ui| {
                ui.label(label("BRUSH"));
                ui.color_edit_button_srgb(&mut brush);
                ui.label(body(rgb_hex(brush)));
                if ui.small_button("Match effect colour").on_hover_text("Use the header colour as the brush colour.").clicked() {
                    brush = s.reddragon.color;
                }
                if ui.small_button("Fill all").on_hover_text("Paint every key with the brush colour and switch to Custom per-key mode.").clicked() {
                    fill_action = Some("fill");
                }
                if ui.small_button("All off").on_hover_text("Set every key to black and switch to Custom per-key mode.").clicked() {
                    fill_action = Some("off");
                }
            });
            ui.add_space(8.0);
            ui.label(label("BRUSH ANIMATION"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                for anim in RdBrushAnim::all() {
                    let selected = s.reddragon.brush_anim == anim;
                    let who = if anim.is_synapsis() { "Synapsis" } else { "keyboard" };
                    let text = format!("{} · {who}", anim.label());
                    let tip = format!("{}. {}", anim.label(), anim.tagline());
                    let clicked = pill_choice(ui, &text, selected, &tip);
                    if clicked {
                        if !selected || (anim.is_synapsis() && s.reddragon.mode != 20) {
                            s.reddragon.brush_anim = anim;
                            if anim.is_synapsis() {
                                s.reddragon.mode = 20;
                            }
                            changed = true;
                        } else if anim.is_synapsis() && s.reddragon.mode == 20 && rd.mode != 20 {
                            // Saved mode is already 20 but the keyboard reports another mode:
                            // clicking the selected pill sends the saved header again.
                            resend_mode20 = true;
                        }
                    }
                }
            });
            let brush_anim = s.reddragon.brush_anim;
            if brush_anim.is_synapsis() {
                if s.reddragon.mode == 20 {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(label("ANIMATE SPEED"));
                        let mut speed = s.reddragon.anim_speed.clamp(1, 5) as u32;
                        if ui.add(egui::Slider::new(&mut speed, 1..=5)).changed() {
                            s.reddragon.anim_speed = speed as u8;
                            changed = true;
                        }
                        ui.label(note(ui, if speed == 1 { "Slowest (1)" } else if speed == 5 { "Fastest (5)" } else { "1 = slowest, 5 = fastest" }));
                    });
                    ui.horizontal(|ui| {
                        ui.label(label("ANIMATE OFFSET"));
                        let mut offset = s.reddragon.anim_offset.min(100) as u32;
                        if ui.add(egui::Slider::new(&mut offset, 0..=100).suffix("%")).changed() {
                            s.reddragon.anim_offset = offset as u8;
                            changed = true;
                        }
                        ui.label(note(ui, if offset == 0 { "All keys in step (0%)" } else if offset >= 100 { "One full cycle left to right (100%)" } else { "Delay from the left edge to the right edge" }));
                    });
                    ui.label(note(ui, &format!(
                        "{} is drawn by Synapsis and sent to the keyboard as EVision live colour frames about 25 times a second while Synapsis runs (the keyboard keeps them only in RAM). The keyboard stores the painted colours as static mode 20 and shows them again when Synapsis exits. Animate Speed and Animate Offset belong to the Synapsis animation: the keyboard has no per-key animation, offset or speed (its modes 1-18 are whole-keyboard effects with one header colour and one global speed).",
                        brush_anim.label()
                    )));
                    if rd.mode != 20 {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(note(ui, &format!(
                                "Synapsis live stream: not streaming now: the keyboard reports mode {} ({}), not Custom per-key (mode 20). While that lasts the keyboard shows its firmware effect.",
                                rd.mode,
                                rd_mode_name(rd.mode)
                            )));
                            if ui.small_button("Send mode 20 to the keyboard").on_hover_text("Write the saved lighting header (mode 20 with the painted colours above) to the keyboard again and start this animation.").clicked() {
                                resend_mode20 = true;
                            }
                        });
                    } else if let Some(reason) = app.live_write_disable_reason(key, spec) {
                        ui.label(note(ui, &format!("Synapsis is not streaming now: {reason}")));
                    } else if app.rd_live.is_streaming() {
                        ui.label(note(ui, &format!("Synapsis live stream: {} frames sent (EVision command 0x12, 25 fps, 128 entries).", app.rd_live.frames_sent())));
                    } else {
                        ui.label(note(ui, "Synapsis live stream: starting."));
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(note(ui, &format!(
                            "Paused: the selected lighting effect is mode {} ({}) and the keyboard shows that firmware effect instead of the per-key colours. {} runs when the keyboard is in Custom per-key (mode 20).",
                            s.reddragon.mode,
                            rd_mode_name(s.reddragon.mode),
                            brush_anim.label()
                        )));
                        if ui.small_button("Switch to Custom per-key (mode 20)").on_hover_text("Send mode 20 to the keyboard and start this Synapsis animation.").clicked() {
                            s.reddragon.mode = 20;
                            changed = true;
                        }
                    });
                }
            } else {
                ui.label(note(ui, "Static is stored in the keyboard: mode 20 keeps the painted colours with Synapsis closed and sends no animation frames. The keyboard's own animated modes are whole-keyboard effects with one header colour, one global speed and one direction; it has no per-key animation, offset or speed. Pick Breathing, Fade, Wave or Spectrum to have Synapsis animate the painted colours; that switches the keyboard to mode 20."));
            }
            ui.add_space(6.0);
            let unit = ((ui.available_width() - 4.0) / RD_BOARD_W).clamp(14.0, 46.0);
            let board_w = unit * RD_BOARD_W;
            let (canvas, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), unit * RD_BOARD_H), egui::Sense::click_and_drag());
            let painter = ui.painter_at(canvas);
            let origin = egui::pos2(canvas.min.x + ((canvas.width() - board_w) * 0.5).max(0.0), canvas.min.y);
            let keys = rd_key_layout();

            // Brush stroke: a press on the board starts a stroke, every key the pointer passes
            // over is painted, and release ends the stroke. A single click paints one key.
            let stroke_id = ui.make_persistent_id(("rd_stroke", key));
            let mut stroke: RdStroke = ui.data(|d| d.get_temp(stroke_id)).unwrap_or_default();
            let pointer_down = ui.input(|i| i.pointer.primary_down());
            let pointer_pos = ui.input(|i| i.pointer.interact_pos());
            if !pointer_down {
                stroke.active = false;
                stroke.last = None;
            }
            let mut paint_path = |from: egui::Pos2, to: egui::Pos2| -> bool {
                let uf = ((from.x - origin.x) / unit, (from.y - origin.y) / unit);
                let ut = ((to.x - origin.x) / unit, (to.y - origin.y) / unit);
                let mut any = false;
                for led in rd_segment_leds(uf, ut) {
                    let idx = led as usize;
                    if idx < s.reddragon.keys.len() && s.reddragon.keys[idx] != brush {
                        s.reddragon.keys[idx] = brush;
                        any = true;
                    }
                }
                any
            };
            let mut painted = false;
            if pointer_down && (stroke.active || resp.is_pointer_button_down_on()) {
                if let Some(pos) = pointer_pos {
                    painted |= paint_path(stroke.last.unwrap_or(pos), pos);
                    stroke.active = true;
                    stroke.last = Some(pos);
                }
            }
            if resp.clicked() || resp.drag_stopped() {
                // A quick click can press and release between two frames, so it never shows a
                // "button down" frame: paint the key under the click here as well.
                if let Some(pos) = resp.interact_pointer_pos() {
                    let from = if resp.drag_stopped() {
                        ui.input(|i| i.pointer.press_origin()).or(stroke.last).unwrap_or(pos)
                    } else {
                        pos
                    };
                    painted |= paint_path(from, pos);
                }
                stroke.active = false;
                stroke.last = None;
            }
            if painted {
                s.reddragon.mode = 20;
                changed = true;
            }
            ui.data_mut(|d| d.insert_temp(stroke_id, stroke));

            // Key currently under the pointer (hover outline + tooltip).
            let hover_led: Option<u8> = if resp.contains_pointer() {
                pointer_pos.and_then(|p| {
                    let u = ((p.x - origin.x) / unit, (p.y - origin.y) / unit);
                    rd_segment_leds(u, u).into_iter().next()
                })
            } else {
                None
            };

            // On-screen preview of the Synapsis brush animation while the keyboard is in
            // Custom per-key mode (mode 20). Static shows the painted colours.
            let preview_anim = brush_anim.is_synapsis() && s.reddragon.mode == 20 && rd.mode == 20;
            let preview_time = app.anim_time;
            let led_pos = rd_led_positions(&keys);
            let gap = (unit * 0.045).clamp(1.2, 2.2);
            let radius = ((unit * 0.13).round() as u8).clamp(4, 7);
            for k in &keys {
                let r = egui::Rect::from_min_size(
                    origin + egui::vec2(k.x * unit, k.y * unit),
                    egui::vec2(k.w * unit, k.h * unit),
                )
                .shrink(gap);
                let painted = s.reddragon.keys.get(k.led as usize).copied().unwrap_or([0, 0, 0]);
                let c = if preview_anim {
                    rd_brush_colour(painted, brush_anim, led_pos.get(k.led as usize).copied().unwrap_or(0.0), preview_time, s.reddragon.anim_speed, s.reddragon.anim_offset)
                } else {
                    painted
                };
                painter.rect_filled(r, CornerRadius::same(radius), rgb32(c));
                let lit = c[0] as u16 + c[1] as u16 + c[2] as u16 > 30;
                let outline = if hover_led == Some(k.led) {
                    Stroke::new(1.6_f32, accent())
                } else if lit {
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45))
                } else {
                    Stroke::new(1.0_f32, border())
                };
                painter.rect_stroke(r, CornerRadius::same(radius), outline, egui::StrokeKind::Inside);
                rd_draw_key_label(&painter, r, k.label, c, unit);
            }
            if let Some(led) = hover_led {
                if let Some(k) = keys.iter().find(|k| k.led == led) {
                    let c = s.reddragon.keys.get(led as usize).copied().unwrap_or([0, 0, 0]);
                    let tip = format!("{} · RGB {},{},{} ({})", k.name, c[0], c[1], c[2], rgb_hex(c));
                    resp.clone().on_hover_text(tip);
                }
            }
            ui.add_space(6.0);
            let lit = keys.iter().filter(|k| s.reddragon.keys.get(k.led as usize).map_or(false, |c| c.iter().any(|b| *b != 0))).count();
            ui.label(note(ui, &format!("{lit} of {} keys are lit. Click a key or press and drag across keys to paint with the brush colour; the keyboard switches to Custom per-key (mode 20) automatically.", keys.len())));
            if preview_anim {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
            }
            ui.add_space(4.0);
            if ui.small_button("Use brush as effect colour").on_hover_text("Copy the brush colour into the header colour used by the other effects.").clicked() {
                fill_action = Some("match");
            }
            if fill_action == Some("fill") {
                for c in s.reddragon.keys.iter_mut() {
                    *c = brush;
                }
                s.reddragon.mode = 20;
                s.reddragon.color = brush;
                changed = true;
            } else if fill_action == Some("off") {
                for c in s.reddragon.keys.iter_mut() {
                    *c = [0, 0, 0];
                }
                s.reddragon.mode = 20;
                changed = true;
            } else if fill_action == Some("match") {
                s.reddragon.color = brush;
                changed = true;
            }
        },
    );
    ui.add_space(6.0);
    ui.label(note(ui, "Per-key colours are stored in the keyboard's custom colour memory (used by mode 20). The header colour for the other effects is the COLOUR control above. Synapsis-rendered brush animations are live colour frames while Synapsis runs; the keyboard itself has no per-key animation."));
    ui.data_mut(|d| d.insert_temp(brush_id, brush));
    ui.add_space(10.0);

    let press_on = s.reddragon.key_press_on;
    section_card(
        ui,
        "Color On Key Press",
        "Chroma-Studio-style reactive effect: a pressed key lights in the chosen colour and fades back. Firmware check on the real K582RGB V2: no key-press reactive mode and no key-event report in the EVision vendor protocol; stored modes 1-18 are whole-keyboard effects and mode 20 is static per-key. Synapsis reads key down and key up with the system raw input listener (Windows raw input on Windows, read-only evdev on Linux) (read-only; it never blocks, suppresses or injects input, so typing and games are not affected) and lights only the pressed key over the per-key layout with EVision live colour frames (command 0x12, RAM only) while Synapsis runs. It keeps working while the window is hidden in the tray.",
        |ui| {
            let mut on = press_on;
            if razer_toggle(ui, &mut on, "Color On Key Press") {
                s.reddragon.key_press_on = on;
                if on && s.reddragon.mode != 20 {
                    // The highlight is drawn over the per-key layout, so the saved look switches
                    // to Custom per-key (mode 20); auto-apply writes it to the keyboard at once.
                    s.reddragon.mode = 20;
                }
                changed = true;
            }
            if on {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(label("COLOUR"));
                    if ui.color_edit_button_srgb(&mut s.reddragon.key_press_color).changed() {
                        changed = true;
                    }
                    ui.label(body(rgb_hex(s.reddragon.key_press_color)));
                });
                ui.horizontal(|ui| {
                    ui.label(label("FADE TIME"));
                    let mut ms = s.reddragon.key_press_fade_ms.clamp(100, 5000);
                    if ui.add(egui::Slider::new(&mut ms, 100..=5000).suffix(" ms")).changed() {
                        s.reddragon.key_press_fade_ms = ms;
                        changed = true;
                    }
                    ui.label(note(ui, "The key stays in the press colour while it is held, then fades back to its painted colour over this time."));
                });
                ui.add_space(4.0);
                ui.label(note(ui, "Handler: Synapsis (software), not the keyboard firmware. Synapsis reads key down and key up with the system raw input listener (Windows raw input on Windows, read-only evdev on Linux) (read-only, never blocks or injects) and sends the live colour frames; the keyboard only stores the static mode 20 colours and sends no key events. The Fn key is handled inside the keyboard and sends no key event, so it does not light on press."));
                if s.reddragon.mode != 20 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(note(ui, &format!(
                            "Paused: the selected lighting effect is mode {} ({}) and the keyboard shows that firmware effect instead of the per-key colours. Color On Key Press runs when the keyboard is in Custom per-key (mode 20).",
                            s.reddragon.mode,
                            rd_mode_name(s.reddragon.mode)
                        )));
                        if ui.small_button("Switch to Custom per-key (mode 20)").on_hover_text("Send mode 20 to the keyboard and start Color On Key Press.").clicked() {
                            s.reddragon.mode = 20;
                            changed = true;
                        }
                    });
                } else if rd.mode != 20 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(note(ui, &format!(
                            "Synapsis live stream: not streaming now: the keyboard reports mode {} ({}), not Custom per-key (mode 20). While that lasts the keyboard shows its firmware effect.",
                            rd.mode,
                            rd_mode_name(rd.mode)
                        )));
                        if ui.small_button("Send mode 20 to the keyboard").on_hover_text("Write the saved lighting header (mode 20 with the painted colours above) to the keyboard again and start Color On Key Press.").clicked() {
                            resend_mode20 = true;
                        }
                    });
                } else if let Some(reason) = app.live_write_disable_reason(key, spec) {
                    ui.label(note(ui, &format!("Synapsis is not streaming now: {reason}")));
                } else if app.raw_input_running() {
                    if app.rd_live.is_streaming() {
                        ui.label(note(ui, &format!(
                            "Synapsis live stream: {} frames sent (EVision command 0x12, 25 fps, 128 entries); {} key(s) lit or fading.",
                            app.rd_live.frames_sent(),
                            app.rd_live.lit_keys()
                        )));
                    } else if s.reddragon.brush_anim.is_synapsis() {
                        ui.label(note(ui, "Synapsis live stream: starting."));
                    } else {
                        ui.label(note(ui, "Synapsis raw input: listening for key down and key up (read-only). No frames are sent while no key is lit; the keyboard shows its stored mode 20 colours."));
                    }
                } else if let Some(err) = app.raw_input_error() {
                    ui.label(note(ui, &format!("Raw input listener did not start: {err}")));
                } else {
                    ui.label(note(ui, "Synapsis raw input: starting the read-only listener."));
                }
            } else {
                ui.label(note(ui, "Off. The keyboard keeps its stored lighting; Synapsis reads no key events."));
            }
        },
    );
    ui.add_space(10.0);
    if changed {
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }
    if resend_mode20 {
        app.resend_reddragon_header(key);
    }
    render_brand_sync_card(app, ui);
}

// ---------------------------------------------------------------------------
// RedDragon key remaps (EVision key table at 0xC0)
// ---------------------------------------------------------------------------

fn reddragon_controls(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let rd = app.device(key).and_then(|d| d.brand_data.as_ref()).and_then(|b| b.reddragon.clone());
    let Some(rd) = rd else {
        ui.label(body("This RedDragon keyboard did not answer the EVision vendor protocol."));
        return;
    };
    if !rd.evision {
        return;
    }
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut changed = false;
    if s.reddragon.keys_table.len() != EVISION_LED_COUNT {
        s.reddragon.keys_table = rd.keys_table.clone();
        changed = true;
    }
    if s.reddragon.base_keys.len() != EVISION_LED_COUNT {
        s.reddragon.base_keys = rd.keys_table.clone();
        changed = true;
    }
    let base = s.reddragon.base_keys.clone();
    let current = s.reddragon.keys_table.clone();

    let remappable: Vec<usize> = (0..EVISION_LED_COUNT.min(base.len()))
        .filter(|i| {
            let e = base[*i];
            e[0] == 0x02 || e[0] == 0x03 && !(e[1] == 0 && e[2] == 0)
        })
        .collect();

    section_card(
        ui,
        "Key remap",
        "RedDragon EVision key table at offset 0xC0 (126 entries x 3 bytes). Each change writes one 3-byte entry, fixes the packet checksum and reads the table back. The keyboard acts on these entries itself.",
        |ui| {
            let win_idx: Vec<usize> = remappable.iter().copied().filter(|i| reddragon_entry_is_win(base[*i])).collect();
            if !win_idx.is_empty() {
                let locked = win_idx.iter().all(|i| current[*i] == reddragon_disabled_entry());
                let mut lock = locked;
                if ui.checkbox(&mut lock, "Lock the Windows key").on_hover_text("Remap the Windows key entries to Disabled, or restore them from the base table. Real key-table writes; no macro or vendor software is involved.").changed() {
                    for i in &win_idx {
                        s.reddragon.keys_table[*i] = if lock { reddragon_disabled_entry() } else { base[*i] };
                    }
                    changed = true;
                }
                ui.add_space(4.0);
            }

            ui.label(label("SELECT A KEY"));
            let sel_id = ui.make_persistent_id(("rd_sel_key", key));
            let mut selected: usize = ui.data_mut(|d| *d.get_temp_mut_or(sel_id, remappable.first().copied().unwrap_or(0)));
            if !remappable.contains(&selected) {
                selected = remappable.first().copied().unwrap_or(0);
            }
            let mut sorted = remappable.clone();
            sorted.sort_by_key(|i| reddragon_key_label(base[*i]));
            egui::ScrollArea::vertical().id_salt(("rd_keys_scroll", key)).max_height(170.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for i in sorted {
                        let changed_mark = current.get(i) != base.get(i);
                        let txt = if changed_mark {
                            format!("{} -> {}", reddragon_key_label(base[i]), reddragon_key_label(current[i]))
                        } else {
                            reddragon_key_label(base[i])
                        };
                        let is_sel = i == selected;
                        let btn = egui::Button::new(RichText::new(txt).size(11.5).color(if is_sel { on_accent() } else if changed_mark { amber() } else { text_dim() }))
                            .fill(if is_sel { accent() } else if changed_mark { surface_2() } else { Color32::TRANSPARENT })
                            .stroke(if is_sel { Stroke::NONE } else { Stroke::new(1.0_f32, border_soft()) })
                            .corner_radius(10)
                            .min_size(egui::vec2(0.0, 24.0));
                        if ui.add(btn).on_hover_text(format!("Entry {i} · base {:02X?} · now {:02X?}", base[i], current.get(i))).clicked() {
                            selected = i;
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.label(label(&format!("EDIT KEY: {}", reddragon_key_label(base.get(selected).copied().unwrap_or([0, 0, 0])).to_ascii_uppercase())));
            let base_e = base.get(selected).copied().unwrap_or(reddragon_disabled_entry());
            let cur_e = current.get(selected).copied().unwrap_or(base_e);
            ui.horizontal_wrapped(|ui| {
                ui.label(body(format!("Current: {}", reddragon_key_label(cur_e))));
                if cur_e != base_e && ui.small_button("Restore default key").on_hover_text("Restore the key-table entry read from the keyboard at scan time.").clicked() {
                    s.reddragon.keys_table[selected] = base_e;
                    changed = true;
                }
                if cur_e != reddragon_disabled_entry() && ui.small_button("Disable this key").on_hover_text("Set this key-table entry to Disabled (02 02 00).").clicked() {
                    s.reddragon.keys_table[selected] = reddragon_disabled_entry();
                    changed = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let mut pick: Option<[u8; 3]> = None;
                egui::ComboBox::from_id_salt(("rd_remap_key", key))
                    .selected_text(RichText::new("Keyboard key...").size(12.0).color(ink()))
                    .width(170.0)
                    .height(300.0)
                    .show_ui(ui, |ui| {
                        for usage in reddragon_key_usage_choices() {
                            let e = [0x02, 0x02, usage];
                            if ui.selectable_label(cur_e == e, hid_key_usage_name(usage)).clicked() {
                                pick = Some(e);
                            }
                        }
                    });
                egui::ComboBox::from_id_salt(("rd_remap_mod", key))
                    .selected_text(RichText::new("Modifier...").size(12.0).color(ink()))
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        for (bit, name) in REDDRAGON_MODIFIER_CHOICES {
                            let e = [0x02, 0x01, *bit];
                            if ui.selectable_label(cur_e == e, *name).clicked() {
                                pick = Some(e);
                            }
                        }
                    });
                egui::ComboBox::from_id_salt(("rd_remap_media", key))
                    .selected_text(RichText::new("Media / shortcut...").size(12.0).color(ink()))
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for (usage, name) in REDDRAGON_MEDIA_CHOICES {
                            let e = [0x03, (*usage >> 8) as u8, *usage as u8];
                            if ui.selectable_label(cur_e == e, *name).clicked() {
                                pick = Some(e);
                            }
                        }
                    });
                if let Some(e) = pick {
                    if e != cur_e {
                        s.reddragon.keys_table[selected] = e;
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);
            ui.data_mut(|d| d.insert_temp(sel_id, selected));
            ui.label(note(ui, "A remapped key sends the new key, modifier or media usage from the keyboard hardware. Clicking a key chip does not press it."));
            ui.label(note(ui, "Macros, onboard hardware profiles, game/scene profiles and USB report rate exist in the RedDragon software only. The EVision layout-1 protocol has no documented command for them here, so Synapsis does not show controls for them."));
        },
    );
    if changed {
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }
}

// ---------------------------------------------------------------------------
// Standard HID keyboard LED indicators
// ---------------------------------------------------------------------------

fn indicators_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut bits = s.keyboard_leds;
    let mut changed = false;
    ui.label(note(ui, "Standard USB HID keyboard LED output report. This is the only keyboard control the device exposes through standard HID; no vendor RGB protocol is assumed."));
    ui.add_space(8.0);
    Frame::new().fill(surface()).stroke(Stroke::new(1.0_f32, border_soft())).corner_radius(CornerRadius::same(soft_radius())).inner_margin(Margin::same(18)).show(ui, |ui| {
        for (bit, name, tip) in [
            (0u8, "Num Lock indicator", "Turn the keyboard Num Lock LED on or off through the standard HID LED output report."),
            (1u8, "Caps Lock indicator", "Turn the keyboard Caps Lock LED on or off through the standard HID LED output report."),
            (2u8, "Scroll Lock indicator", "Turn the keyboard Scroll Lock LED on or off through the standard HID LED output report."),
        ] {
            let mut on = bits & (1 << bit) != 0;
            if ui.checkbox(&mut on, name).on_hover_text(tip).changed() {
                if on { bits |= 1 << bit; } else { bits &= !(1 << bit); }
                changed = true;
            }
            ui.add_space(4.0);
        }
        ui.label(note(ui, "Each toggle writes one standard HID output report with the three LED bits."));
    });
    if changed {
        s.keyboard_leds = bits & 0x07;
        let slot = app.data.settings_for_device(key, spec);
        *slot = s;
        app.dirty();
    }
}

// ---------------------------------------------------------------------------
// Info tab
// ---------------------------------------------------------------------------

fn kv(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).size(11.0).color(muted_fg()));
        ui.label(RichText::new(v).size(12.0).strong().color(ink()));
    });
}

fn info_tab_brand(ui: &mut egui::Ui, dev: &RuntimeDevice) {
    let spec = &dev.spec;
    Frame::new().fill(surface()).stroke(Stroke::new(1.0_f32, border_soft())).corner_radius(CornerRadius::same(soft_radius())).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.label(h3("Device information"));
        kv(ui, "Name", &spec.name);
        kv(ui, "Brand", spec.brand.label());
        kv(ui, "Backend", spec.brand.backend_label());
        kv(ui, "Connection", &dev.connection_label());
        kv(ui, "Vendor / Product", &spec.pid_label());
        kv(ui, "Category", spec.category.label());
        kv(ui, "Capabilities", &spec.capabilities.summary());
        if let Some(fw) = &dev.firmware {
            kv(ui, "Firmware", &format!("{}.{}.{}.{}", fw.0, fw.1, fw.2, fw.3));
        }
        if let Some((pct, charging)) = dev.battery {
            kv(ui, "Battery", &format!("{pct}%{}", if charging { " (charging)" } else { "" }));
        }
        if let Some(data) = &dev.brand_data {
            kv(ui, "Protocol", &data.protocol);
            ui.add_space(6.0);
            if let Some(ld) = &data.logitech {
                kv(ui, "HID++ device index", &format!("0x{:02X}", ld.device_index));
                if let Some(fw) = &ld.firmware {
                    kv(ui, "Firmware", fw);
                }
                let feats: Vec<String> = ld.features.iter().map(|(id, idx)| format!("0x{id:04X} (index {idx})")).collect();
                kv(ui, "HID++ features", &if feats.is_empty() { "none answered".into() } else { feats.join(", ") });
                kv(ui, "Onboard profile slots", &ld.onboard_profiles.to_string());
                kv(ui, "Onboard memory verified", if ld.onboard_usable { "yes (CRC check passed on profile memory)" } else { "no (profile read or CRC check failed; onboard controls hidden)" });
                if ld.onboard_usable {
                    kv(ui, "Onboard mode", if ld.onboard_mode == 1 { "onboard (1)" } else if ld.onboard_mode == 2 { "software / host (2)" } else { "unknown" });
                    kv(ui, "Current profile", &format!("{} (format {})", ld.current_profile, ld.profile_format));
                    kv(ui, "Button layers", &format!("{} slots · G-Shift {}, DPI shift {}", ld.button_count, if ld.has_gshift { "yes" } else { "no" }, if ld.has_dpi_shift { "yes" } else { "no" }));
                }
                if ld.dpi_min >= 50 && ld.dpi_max > ld.dpi_min {
                    kv(ui, "DPI limits", &format!("{}–{} DPI, step {}", ld.dpi_min, ld.dpi_max, ld.dpi_step));
                }
                kv(ui, "Buttons reported", &ld.button_count.to_string());
                if !ld.lighting_zones.is_empty() {
                    let z: Vec<String> = ld.lighting_zones.iter().map(|z| format!("{}: {} effect(s)", zone_title(z.location, z.index), z.effects.len())).collect();
                    kv(ui, "Lighting zones (0x8070)", &z.join(", "));
                } else if ld.has_lighting_feature {
                    ui.label(note(ui, "The probe saw a lighting feature but it did not answer a usable zone list, so lighting controls are hidden."));
                }
                for p in &ld.onboard_data {
                    if p.valid_crc && p.enabled {
                        kv(ui, &format!("Profile {}", p.number), &format!("sector 0x{:04X} · {} · {} Hz · DPI {:?} · {}", p.sector, if !p.enabled { "disabled" } else if p.valid_crc { "CRC ok" } else { "CRC bad" }, p.report_rate_hz, p.dpi_slots, if p.name.is_empty() { "(unnamed)" } else { p.name.as_str() }));
                    }
                }
            }
            if let Some(rd) = &data.reddragon {
                if rd.evision {
                    kv(ui, "EVision vendor interface", &format!("path {}, caps {:02X?}", rd.vendor_interface, rd.caps));
                    kv(ui, "Lighting header", &format!("mode {} · brightness {} · speed {} · direction {} · flag {} · RGB {}", rd.mode, rd.brightness, rd.speed, rd.direction, rd.multicolor, rgb_hex(rd.color)));
                    let lit = rd.keys.iter().filter(|c| c.iter().any(|b| *b != 0)).count();
                    kv(ui, "Per-key colours", &format!("{} LEDs read · {} lit", rd.keys.len(), lit));
                    kv(ui, "Key table", &format!("{} entries read at offset 0xC0", rd.keys_table.len()));
                    ui.label(note(ui, "EVision layout 1 covers lighting, per-key colours and single-key remaps. Macros, hardware profiles and report rate have no documented layout-1 command here, so they are not shown."));
                }
            }
            ui.label(note(ui, &format!(
                "HID collection: usage page 0x{:04X}, usage 0x{:04X}; input {} B, output {} B, feature {} B; descriptor buttons {}.",
                data.usage_page, data.usage, data.input_report_len, data.output_report_len, data.feature_report_len, data.hid_buttons
            )));
            ui.label(note(ui, &data.note));
        }
        ui.add_space(6.0);
        let chips = cap_chips(&spec.capabilities);
        if chips.is_empty() {
            ui.label(note(ui, "No setting control is available for this device. Only the real device information above is shown."));
        } else {
            ui.horizontal_wrapped(|ui| {
                for (tag, tc) in chips {
                    badge(ui, tag, tc);
                }
            });
        }
        ui.add_space(6.0);
        ui.label(note(ui, "Controls appear only for capabilities that this backend detected on the connected device. Nothing is simulated."));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_name(keys: &[RdKey], name: &str) -> RdKey {
        *keys.iter().find(|k| k.name == name).unwrap_or_else(|| panic!("missing key {name}"))
    }

    #[test]
    fn reddragon_layout_matches_the_evision_led_map() {
        let keys = rd_key_layout();
        assert_eq!(keys.len(), 104, "full-size ANSI board has 104 keys");
        // EVision LED slots (row * 21 + column) as documented by OpenRGB and OpenEVision.
        let expected: [(&str, u8); 76] = [
            ("Esc", 0), ("F1", 1), ("F2", 2), ("F3", 3), ("F4", 4), ("F5", 5), ("F6", 6),
            ("F7", 7), ("F8", 8), ("F9", 9), ("F10", 10), ("F11", 11), ("F12", 12),
            ("Print Screen", 14), ("Scroll Lock", 15), ("Pause", 16),
            ("`", 21), ("1", 22), ("2", 23), ("3", 24), ("4", 25), ("5", 26), ("6", 27),
            ("7", 28), ("8", 29), ("9", 30), ("0", 31), ("-", 32), ("=", 33), ("Backspace", 34),
            ("Insert", 35), ("Home", 36), ("Page Up", 37), ("Num Lock", 38), ("Keypad /", 39),
            ("Keypad *", 40), ("Keypad -", 41),
            ("Tab", 42), ("Q", 43), ("W", 44), ("E", 45), ("R", 46), ("T", 47), ("Y", 48),
            ("U", 49), ("I", 50), ("O", 51), ("P", 52), ("[", 53), ("]", 54), ("\\", 55),
            ("Delete", 56), ("End", 57), ("Page Down", 58), ("Keypad 7", 59), ("Keypad 8", 60),
            ("Keypad 9", 61), ("Keypad +", 62),
            ("Caps Lock", 63), ("Enter", 76), ("Keypad Enter", 104),
            ("Left Shift", 84), ("Right Shift", 97), ("Up arrow", 99),
            ("Left Ctrl", 105), ("Left Win", 106), ("Left Alt", 107), ("Space", 108),
            ("Right Alt", 109), ("Fn", 110), ("Menu", 111), ("Right Ctrl", 113),
            ("Left arrow", 119), ("Down arrow", 120), ("Right arrow", 121), ("Keypad 0", 123),
        ];
        for (name, led) in expected {
            assert_eq!(by_name(&keys, name).led, led, "{name} LED slot");
        }
        // Spot checks for the rest of the rows.
        assert_eq!(by_name(&keys, "A").led, 64);
        assert_eq!(by_name(&keys, "L").led, 72);
        assert_eq!(by_name(&keys, ";").led, 73);
        assert_eq!(by_name(&keys, "'").led, 74);
        assert_eq!(by_name(&keys, "Keypad 4").led, 80);
        assert_eq!(by_name(&keys, "Keypad 6").led, 82);
        assert_eq!(by_name(&keys, "Z").led, 86);
        assert_eq!(by_name(&keys, "/").led, 95);
        assert_eq!(by_name(&keys, "Keypad 1").led, 101);
        assert_eq!(by_name(&keys, "Keypad 3").led, 103);
        assert_eq!(by_name(&keys, "Keypad .").led, 124);
        // The F-row starts at F1 on LED 1: nothing is shifted by one.
        for i in 0..12u8 {
            let f = format!("F{}", i + 1);
            assert_eq!(by_name(&keys, &f).led, i + 1, "{f} is on LED {}", i + 1);
        }
        // The board shows exactly the 104 real keys, each with a name and its own LED slot.
        // The 22 EVision slots with no key on the 104-key ANSI board are not drawn or listed.
        assert_eq!(keys.len(), 104, "104 real keys on the board");
        for k in &keys {
            assert!(!k.name.trim().is_empty() && !k.label.trim().is_empty(), "LED {} has a key name", k.led);
            assert!(!k.name.to_ascii_lowercase().contains("other led"), "no unnamed extra entry (LED {})", k.led);
            assert!(!RD_UNUSED_LEDS.contains(&k.led), "LED {} has no key", k.led);
        }
        let mut seen = [0u8; 126];
        for k in &keys {
            seen[k.led as usize] += 1;
        }
        for (led, n) in seen.iter().enumerate() {
            let unused = RD_UNUSED_LEDS.contains(&(led as u8));
            assert_eq!(*n, if unused { 0 } else { 1 }, "LED {led} belongs to {} key(s)", n);
        }
    }

    #[test]
    fn reddragon_layout_uses_real_key_sizes() {
        let keys = rd_key_layout();
        let w = |name: &str| by_name(&keys, name).w;
        let h = |name: &str| by_name(&keys, name).h;
        assert_eq!(w("Tab"), 1.5);
        assert_eq!(w("Caps Lock"), 1.75);
        assert_eq!(w("Left Shift"), 2.25);
        assert_eq!(w("Right Shift"), 2.75);
        assert_eq!(w("Space"), 6.25);
        assert_eq!(w("Enter"), 2.25);
        assert_eq!(w("Backspace"), 2.0);
        assert_eq!(w("Keypad 0"), 2.0);
        assert_eq!(w("Left Ctrl"), 1.25);
        assert_eq!(w("Right Ctrl"), 1.25);
        assert_eq!(h("Keypad +"), 2.0);
        assert_eq!(h("Keypad Enter"), 2.0);
        // Row offsets: F-row sits above an offset number row; letters are staggered.
        assert_eq!(by_name(&keys, "F1").y, 0.0);
        assert_eq!(by_name(&keys, "1").y, 1.5);
        assert_eq!(by_name(&keys, "Tab").x, 0.0);
        assert_eq!(by_name(&keys, "Q").x, 1.5);
        assert_eq!(by_name(&keys, "Caps Lock").x, 0.0);
        assert_eq!(by_name(&keys, "A").x, 1.75);
        assert_eq!(by_name(&keys, "Left Shift").x, 0.0);
        assert_eq!(by_name(&keys, "Z").x, 2.25);
        // Main block ends at 15u on the rows below the F-row; numpad ends at 22.5u.
        for name in ["Backspace", "\\", "Enter", "Right Shift", "Right Ctrl"] {
            let k = by_name(&keys, name);
            assert!((k.x + k.w - 15.0).abs() < 0.001, "{name} ends the 15u main block");
        }
        let kpe = by_name(&keys, "Keypad Enter");
        assert!((kpe.x + kpe.w - RD_BOARD_W).abs() < 0.001);
        // No key overlaps another and all stay inside the board.
        for (i, a) in keys.iter().enumerate() {
            assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= RD_BOARD_W + 0.001 && a.y + a.h <= 6.5 + 0.001, "{} inside board", a.name);
            for b in keys.iter().skip(i + 1) {
                let overlap_x = a.x + a.w - b.x > 0.001 && b.x + b.w - a.x > 0.001;
                let overlap_y = a.y + a.h - b.y > 0.001 && b.y + b.h - a.y > 0.001;
                assert!(!(overlap_x && overlap_y), "{} overlaps {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn brush_path_paints_every_key_it_passes_over() {
        // A single click paints the one key under the pointer.
        assert_eq!(rd_segment_leds((2.5, 0.5), (2.5, 0.5)), vec![1], "click on F1");
        assert_eq!(rd_segment_leds((6.875, 6.0), (6.875, 6.0)), vec![108], "click on Space");
        // A fast drag from Q to E crosses Q, W and E.
        assert_eq!(rd_segment_leds((2.0, 3.0), (4.0, 3.0)), vec![43, 44, 45]);
        // Esc to F4 crosses the empty gap and every F-key in between.
        assert_eq!(rd_segment_leds((0.5, 0.5), (5.5, 0.5)), vec![0, 1, 2, 3, 4]);
        // Diagonal drag from F1 down to A crosses 2, Q and A.
        assert_eq!(rd_segment_leds((2.5, 0.5), (2.25, 4.0)), vec![1, 23, 43, 64]);
        // Nav cluster to numpad crosses the gap between the blocks.
        assert_eq!(rd_segment_leds((17.75, 2.0), (19.0, 2.0)), vec![37, 38]);
        // No key in the gap between Esc and F1.
        assert!(rd_segment_leds((1.5, 0.5), (1.5, 0.5)).is_empty());
        // The empty strip below the board has no LEDs: the page shows only real keys.
        assert!(rd_segment_leds((0.7, 7.2), (2.7, 7.2)).is_empty());
    }

    #[test]
    fn reddragon_live_map_follows_the_key_table() {
        // Full 128-entry key table read from the real K582RGB V2 (320F:5000), offset 0xC0..0x240.
        let hex = "020229 020235 02022B 020239 020102 020101 020253 D0A201 02023A 02021E 020214 020204 020264 020108 020254 D0A202 02023B 02021F 02021A 020216 02021D 020104 020255 D0A203 02023C 020220 020208 020207 02021B 020291 020256 D0A204 02023D 020221 020215 020209 020206 02028B 02025F D0A205 02023E 020222 020217 02020A 020219 02022C 020260 D0A206 02023F 020223 02021C 02020B 020205 02028A 020261 D0A207 020240 020224 020218 02020D 020211 020288 02025C D0A208 020241 020225 02020C 02020E 020210 020290 02025D 020000 020242 020226 020212 02020F 020236 020140 02025E 020000 020243 020227 020213 020233 020237 050202 020257 03EA00 020244 02022D 02022F 020234 020238 020265 02025A 038301 020245 02022E 020230 020232 020287 020110 02025B 03CD00 020246 02022A 020231 020228 020120 020250 020262 03E900 020247 020249 02024C 02024B 020252 020251 020263 020289 020248 02024A 02024D 02024E 020259 02024F 020258 020285";
        let table: Vec<[u8; 3]> = hex
            .split_whitespace()
            .map(|s| [u8::from_str_radix(&s[0..2], 16).unwrap(), u8::from_str_radix(&s[2..4], 16).unwrap(), u8::from_str_radix(&s[4..6], 16).unwrap()])
            .collect();
        assert_eq!(table.len(), 128);
        let (map, pos) = rd_live_map(&table);
        assert_eq!(map.len(), 128);
        assert_eq!(pos.len(), 126);
        let keys = rd_key_layout();
        let led_of = |n: &str| by_name(&keys, n).led;
        // Live entry 0 is Escape, 1 is Backquote, 8 is F1, 9 is 1, 126 is Keypad Enter.
        assert_eq!(map[0], led_of("Esc"));
        assert_eq!(map[1], led_of("`"));
        assert_eq!(map[8], led_of("F1"));
        assert_eq!(map[9], led_of("1"));
        assert_eq!(map[13], led_of("Left Win"));
        assert_eq!(map[126], led_of("Keypad Enter"));
        // Every named key is addressed exactly once by the live table.
        let mut hit = [0u8; 126];
        for led in &map {
            if *led != 255 {
                hit[*led as usize] += 1;
            }
        }
        for k in &keys {
            assert_eq!(hit[k.led as usize], 1, "{} is addressed once", k.name);
        }
        assert_eq!(map.iter().filter(|l| **l != 255).count(), 104);
        // Media codes, ISO-only keys and unused matrix entries stay dark in live frames.
        let dark = [7usize, 12, 15, 23, 29, 31, 37, 39, 47, 53, 55, 61, 63, 69, 71, 79, 87, 95, 99, 100, 103, 111, 119, 127];
        for (i, led) in map.iter().enumerate() {
            assert_eq!(*led == 255, dark.contains(&i), "live entry {i}");
        }
        // Horizontal position runs only over real keys, left to right.
        assert!(pos[led_of("Esc") as usize] < pos[led_of("Keypad .") as usize]);
        assert!((pos[led_of("Esc") as usize] - 0.5 / RD_BOARD_W).abs() < 0.001);
    }

    #[test]
    fn color_on_key_press_maps_scan_codes_to_live_entries() {
        // Full 128-entry key table read from the real K582RGB V2 (320F:5000), offset 0xC0..0x240.
        let hex = "020229 020235 02022B 020239 020102 020101 020253 D0A201 02023A 02021E 020214 020204 020264 020108 020254 D0A202 02023B 02021F 02021A 020216 02021D 020104 020255 D0A203 02023C 020220 020208 020207 02021B 020291 020256 D0A204 02023D 020221 020215 020209 020206 02028B 02025F D0A205 02023E 020222 020217 02020A 020219 02022C 020260 D0A206 02023F 020223 02021C 02020B 020205 02028A 020261 D0A207 020240 020224 020218 02020D 020211 020288 02025C D0A208 020241 020225 02020C 02020E 020210 020290 02025D 020000 020242 020226 020212 02020F 020236 020140 02025E 020000 020243 020227 020213 020233 020237 050202 020257 03EA00 020244 02022D 02022F 020234 020238 020265 02025A 038301 020245 02022E 020230 020232 020287 020110 02025B 03CD00 020246 02022A 020231 020228 020120 020250 020262 03E900 020247 020249 02024C 02024B 020252 020251 020263 020289 020248 02024A 02024D 02024E 020259 02024F 020258 020285";
        let table: Vec<[u8; 3]> = hex
            .split_whitespace()
            .map(|s| [u8::from_str_radix(&s[0..2], 16).unwrap(), u8::from_str_radix(&s[2..4], 16).unwrap(), u8::from_str_radix(&s[4..6], 16).unwrap()])
            .collect();
        let (map, _) = rd_live_map(&table);
        let entries = rd_press_scan_map(&table);
        // 103 of the 104 layout keys have a scan code: every key except Fn (handled inside the
        // keyboard, no key event).
        assert_eq!(entries.len(), 103);
        assert!(rd_scan_for_key("Fn").is_none());
        let keys = rd_key_layout();
        let mut seen = std::collections::HashSet::new();
        for e in &entries {
            assert!(seen.insert(e.scan), "scan code {:?} is mapped once", e.scan);
            let led = map[e.live as usize];
            let k = keys.iter().find(|k| k.led == led).unwrap_or_else(|| panic!("live entry {} lights no key", e.live));
            assert_eq!(k.label, e.label, "live entry {} label", e.live);
            assert_eq!(rd_scan_for_key(k.name), Some(e.scan), "scan code of {}", k.name);
        }
        // Known keys: D = 0x20, Up arrow = extended 0x48, Keypad 8 = 0x48, Pause = E1 1D,
        // Right Ctrl = extended 0x1D, Left Win = extended 0x5B, Keypad Enter = extended 0x1C.
        let scan_by_name = |name: &str| {
            let led = keys.iter().find(|k| k.name == name).unwrap_or_else(|| panic!("key {name}")).led;
            entries.iter().find(|e| map[e.live as usize] == led).map(|e| e.scan)
        };
        assert_eq!(scan_by_name("D"), Some((0x20, false, false)));
        assert_eq!(scan_by_name("Up arrow"), Some((0x48, true, false)));
        assert_eq!(scan_by_name("8"), Some((0x09, false, false)));
        assert_eq!(scan_by_name("Keypad 8"), Some((0x48, false, false)));
        assert_eq!(scan_by_name("Pause"), Some((0x1D, false, true)));
        assert_eq!(scan_by_name("Left Ctrl"), Some((0x1D, false, false)));
        assert_eq!(scan_by_name("Right Ctrl"), Some((0x1D, true, false)));
        assert_eq!(scan_by_name("Left Win"), Some((0x5B, true, false)));
        assert_eq!(scan_by_name("Enter"), Some((0x1C, false, false)));
        assert_eq!(scan_by_name("Keypad Enter"), Some((0x1C, true, false)));
    }
}
