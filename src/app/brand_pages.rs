//! Device pages for non-Razer brands (Logitech HID++ 2.0, RedDragon standard USB HID).
//! Every tab, section and control is driven by real capabilities from the brand backend.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, RuntimeDevice, SynapsisApp};
use crate::core::model::*;

fn brand_color(brand: Brand) -> Color32 {
    match brand {
        Brand::Razer => ACCENT,
        Brand::Logitech => CYAN,
        Brand::RedDragon => MAGENTA,
    }
}

fn cap_chips(caps: &Capabilities) -> Vec<(&'static str, Color32)> {
    let mut v = Vec::new();
    if caps.dpi {
        v.push(("DPI", ACCENT));
    }
    if !caps.polling_rates.is_empty() {
        v.push(("REPORT RATE", CYAN));
    }
    if caps.battery {
        v.push(("BATTERY", ACCENT));
    }
    if caps.standard_leds {
        v.push(("KEYBOARD LEDS", CYAN));
    }
    if caps.buttons > 0 {
        v.push(("BUTTONS", PURPLE));
    }
    if caps.wireless {
        v.push(("WIRELESS", AMBER));
    }
    if caps.onboard_profiles > 0 {
        v.push(("ONBOARD MEMORY", ACCENT));
    }
    v
}

/// Compact device card for non-Razer hardware. Shows the real name, brand, connection state,
/// battery and only the capability badges that the backend detected.
pub fn list_card(app: &SynapsisApp, ui: &mut egui::Ui, dev: &RuntimeDevice, card_w: f32, open_key: &mut Option<String>) {
    let spec = &dev.spec;
    let settings = app.data.settings_for_device_ref(&dev.key, spec);
    let display_name = settings.display_name(spec).to_string();
    let brand = spec.brand;
    let conn = dev.connection_label();
    ui.vertical(|ui| {
        ui.set_width(card_w);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 32)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(card_w - 32.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&display_name).size(15.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge(ui, "DETECTED", ACCENT);
                    });
                });
                ui.horizontal(|ui| {
                    badge(ui, brand.label().to_ascii_uppercase().as_str(), brand_color(brand));
                    tiny_tag(ui, spec.pid_label().as_str(), CYAN);
                    ui.label(RichText::new(format!("· {}", spec.category.label())).size(11.5).color(MUTED));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    status_dot(ui, true, &conn);
                    if let Some((pct, charging)) = dev.battery {
                        ui.label(RichText::new(format!("· battery {pct}%{}", if charging { " +" } else { "" })).size(11.5).color(AMBER));
                    }
                });
                ui.add_space(6.0);
                let mut chips = cap_chips(&spec.capabilities);
                if brand == Brand::Logitech && !dev.brand_data.as_ref().and_then(|b| b.logitech.as_ref()).map(|l| l.onboard_usable).unwrap_or(false) {
                    chips.retain(|(tag, _)| *tag != "ONBOARD MEMORY");
                }
                if chips.is_empty() {
                    ui.label(RichText::new("Information only. No setting control is exposed for this device.").size(11.0).color(MUTED));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                        for (tag, tc) in chips {
                            badge(ui, tag, tc);
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Open device").on_hover_text("Open this device's settings page. Only detected controls are shown.").clicked() {
                        *open_key = Some(dev.key.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} HID path(s)", dev.interfaces.len())).size(10.5).color(MUTED));
                    });
                });
            });
    });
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
            ui.label(RichText::new(format!("DEVICES / {}", spec.category.label().to_ascii_uppercase())).size(10.0).strong().color(ACCENT));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&display_name).size(24.0).strong().color(TEXT));
                badge(ui, brand.label().to_ascii_uppercase().as_str(), brand_color(brand));
                badge(ui, spec.category.tag(), CYAN);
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
            let btn = egui::Button::new(RichText::new(label_text).size(11.5).strong().color(if selected { DARK_TEXT } else { Color32::from_rgb(175, 175, 175) }))
                .fill(if selected { ACCENT } else { Color32::TRANSPARENT })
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

    match app.device_tab {
        DeviceDetailTab::Performance => logitech_performance(app, ui, &key, &spec),
        DeviceDetailTab::Indicators => indicators_tab(app, ui, &key, &spec),
        _ => info_tab_brand(ui, dev),
    }
}

fn section_card(ui: &mut egui::Ui, heading: &str, help: &str, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
        .corner_radius(CornerRadius::same(6))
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
            .color(if selected { DARK_TEXT } else { TEXT_DIM }),
    )
    .fill(if selected { ACCENT } else { SURFACE_2 })
    .stroke(if selected { Stroke::NONE } else { Stroke::new(1.0_f32, BORDER) })
    .corner_radius(14)
    .min_size(egui::vec2(0.0, 28.0));
    ui.add(btn).on_hover_text(tip).clicked()
}

fn logitech_performance(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let caps = &spec.capabilities;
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

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        if caps.dpi {
            badge(ui, "DPI", ACCENT);
        }
        if !caps.polling_rates.is_empty() {
            badge(ui, "REPORT RATE", CYAN);
        }
        if caps.onboard_profiles > 0 && ld.as_ref().map(|l| l.onboard_usable).unwrap_or(false) {
            badge(ui, "ONBOARD MEMORY", ACCENT);
        }
        ui.label(note(
            ui,
            "Changes apply live to the mouse and are read back. Only settings this device reports are shown.",
        ));
    });
    ui.add_space(8.0);

    if caps.dpi {
        section_card(
            ui,
            "DPI",
            "ADJUSTABLE_DPI 0x2201. The slider snaps to the step read from the mouse. The EXACT DPI box accepts any value in the device range. Each change sends one setSensorDpi and reads the value back.",
            |ui| {
                if s.performance.dpi_stages.is_empty() {
                    s.performance
                        .dpi_stages
                        .push(ld.as_ref().and_then(|l| l.dpi).unwrap_or(1600));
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

    if !caps.polling_rates.is_empty() {
        section_card(
            ui,
            "Report rate",
            "Report period in milliseconds over HID++ 0x8060. Each button sends one setReportRate and reads it back.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    for hz in &caps.polling_rates {
                        let selected = s.performance.polling_rate == *hz;
                        if pill_choice(
                            ui,
                            &format!("{hz} Hz"),
                            selected,
                            &format!("Set the report rate to {hz} Hz. Sends one HID++ report-rate command and reads it back."),
                        ) && !selected
                        {
                            s.performance.polling_rate = *hz;
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);
                let rates: Vec<String> = caps.polling_rates.iter().map(|h| format!("{h} Hz")).collect();
                ui.label(note(
                    ui,
                    &format!(
                        "Active rate: {} Hz. Device lists: {}.",
                        s.performance.polling_rate,
                        rates.join(", ")
                    ),
                ));
            },
        );
        ui.add_space(10.0);
    }

    let onboard_usable = ld.as_ref().map(|l| l.onboard_usable).unwrap_or(false);
    if caps.onboard_profiles > 0 && onboard_usable {
        section_card(
            ui,
            "Onboard memory",
            "HID++ 0x8100 onboard profiles. Onboard mode writes the active DPI stages, the active stage and the report rate into the selected profile, verifies the CRC and read-back, makes that profile current and switches the mouse to onboard mode. Software mode returns the mouse to live settings from Synapsis.",
            |ui| {
                ui.label(note(
                    ui,
                    &format!(
                        "This mouse reports {} onboard profiles. In onboard mode, settings stay on the mouse when Synapsis is closed.",
                        caps.onboard_profiles
                    ),
                ));
                ui.add_space(8.0);
                ui.label(label("MODE"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    if pill_choice(
                        ui,
                        "Software mode",
                        !s.onboard_mode,
                        "Software mode: the mouse follows live settings from Synapsis while it runs. No onboard profile is written.",
                    ) && s.onboard_mode
                    {
                        s.onboard_mode = false;
                        changed = true;
                    }
                    if pill_choice(
                        ui,
                        "Onboard mode",
                        s.onboard_mode,
                        "Onboard mode: Synapsis writes the current settings into the selected profile on the mouse, makes it active and switches the mouse to onboard mode. Settings stay on the mouse with Synapsis closed.",
                    ) && !s.onboard_mode
                    {
                        s.onboard_mode = true;
                        changed = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(label("PROFILE"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    for n in 1..=caps.onboard_profiles {
                        let selected = s.onboard_profile == n;
                        if pill_choice(
                            ui,
                            &format!("Profile {n}"),
                            selected,
                            &format!("Use onboard profile {n}. In onboard mode, changing the profile writes the current settings into it and makes it the current profile."),
                        ) && !selected
                        {
                            s.onboard_profile = n;
                            changed = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "ACTIVE", ACCENT);
                    ui.label(body(format!(
                        "Profile {} of {} · {}",
                        s.onboard_profile.clamp(1, caps.onboard_profiles),
                        caps.onboard_profiles,
                        if s.onboard_mode {
                            "onboard mode (settings stay on the mouse)"
                        } else {
                            "software mode (live settings)"
                        }
                    )));
                });
                if let Some((k, ok, msg)) = &app.onboard_status {
                    if k == key {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(msg)
                                .size(12.0)
                                .color(if *ok { ACCENT } else { AMBER }),
                        );
                    }
                }
                ui.add_space(4.0);
                ui.label(note(
                    ui,
                    "Only DPI stages, the active stage and report rate are written to the onboard profile. Button and lighting layouts are not verified for this device, so those controls are not shown.",
                ));
            },
        );
        ui.add_space(10.0);
    }

    if !caps.dpi && caps.polling_rates.is_empty() && !(caps.onboard_profiles > 0 && onboard_usable) {
        ui.label(body(
            "This Logitech device did not report DPI, report rate or usable onboard profile features.",
        ));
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
}

fn indicators_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut s = app.data.settings_for_device_ref(key, spec);
    let mut bits = s.keyboard_leds;
    let mut changed = false;
    ui.label(note(ui, "Standard USB HID keyboard LED output report. This is the only keyboard control the device exposes through standard HID; no vendor RGB protocol is assumed."));
    ui.add_space(8.0);
    Frame::new().fill(SURFACE).stroke(Stroke::new(1.0_f32, BORDER_SOFT)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::same(18)).show(ui, |ui| {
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

fn kv(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).size(11.0).color(MUTED));
        ui.label(RichText::new(v).size(12.0).strong().color(TEXT));
    });
}

fn info_tab_brand(ui: &mut egui::Ui, dev: &RuntimeDevice) {
    let spec = &dev.spec;
    Frame::new().fill(SURFACE).stroke(Stroke::new(1.0_f32, BORDER_SOFT)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::same(18)).show(ui, |ui| {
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
                kv(ui, "Onboard memory verified", if ld.onboard_usable { "yes (read-only CRC check passed)" } else { "no (profile read or CRC check failed; onboard controls hidden)" });
                if ld.dpi_min >= 50 && ld.dpi_max > ld.dpi_min {
                    kv(ui, "DPI limits", &format!("{}–{} DPI, step {}", ld.dpi_min, ld.dpi_max, ld.dpi_step));
                }
                kv(ui, "Buttons reported", &ld.button_count.to_string());
                if ld.has_lighting_feature {
                    ui.label(note(ui, "RGB_EFFECTS feature 0x8071 is present on this device. Its effect layout is not verified in this build, so no lighting controls are shown."));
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
