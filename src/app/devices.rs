//! Devices: My Devices fleet, catalog browser, add-by-PID and the per-device editor.

use eframe::egui::{self, Color32, ComboBox, CornerRadius, Frame, Margin, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, DevicesTab, Page, RuntimeDevice, SynapsisApp};
use crate::core::catalog;
use crate::core::lighting::quick_frame;
use crate::core::model::*;
use crate::driver::{self, LogLevel};

fn cap_badges(caps: &Capabilities) -> Vec<(&'static str, Color32)> {
    let mut v = Vec::new();
    if caps.per_key {
        v.push(("PER-KEY", CYAN));
    }
    if caps.dpi {
        v.push(("DPI", ACCENT));
    }
    if caps.remap {
        v.push(("REMAP", PURPLE));
    }
    if !caps.polling_rates.is_empty() {
        v.push(("POLLING", CYAN));
    }
    if caps.wireless {
        v.push(("WIRELESS", AMBER));
    }
    if caps.audio {
        v.push(("AUDIO", MAGENTA));
    }
    if caps.spatial_audio {
        v.push(("SPATIAL", MAGENTA));
    }
    if caps.haptics {
        v.push(("SENSA HD", MAGENTA));
    }
    if caps.rapid_trigger {
        v.push(("RAPID TRIGGER", AMBER));
    }
    if caps.analog {
        v.push(("ANALOG", AMBER));
    }
    if caps.battery {
        v.push(("BATTERY", ACCENT));
    }
    if caps.microphone {
        v.push(("MIC", MAGENTA));
    }
    if caps.scroll_wheel {
        v.push(("SCROLL WHEEL", TEXT_DIM));
    }
    if caps.calibration {
        v.push(("CALIBRATION", TEXT_DIM));
    }
    if caps.hypershift {
        v.push(("HYPERSHIFT", PURPLE));
    }
    if caps.game_mode {
        v.push(("GAME MODE", TEXT_DIM));
    }
    v
}

fn origin_label(origin: DeviceOrigin) -> (&'static str, Color32) {
    match origin {
        DeviceOrigin::Detected => ("DETECTED", ACCENT),
    }
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    if app.device_detail && app.selected_runtime().is_some() {
        detail_ui(app, ui);
    } else {
        list_ui(app, ui);
    }
}

// ---------------------------------------------------------------------------
// List view
// ---------------------------------------------------------------------------

fn list_ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut rescan = false;
    page_header(
        ui,
        "Hardware",
        "Devices",
        "Detected Razer hardware and a catalog of models. Scans are read-only and never write to a device.",
        |ui| {
            if secondary_button(ui, "Rescan HID").clicked() {
                rescan = true;
            }
        },
    );

    // Tabs: green solid pill for the selected tab, plain grey for the other.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for tab in [DevicesTab::Mine, DevicesTab::Catalog] {
            let selected = app.devices_tab == tab;
            let (fill, stroke, fg) = if selected {
                (ACCENT, Stroke::NONE, DARK_TEXT)
            } else {
                (Color32::TRANSPARENT, Stroke::NONE, Color32::from_rgb(175, 175, 175))
            };
            let label_text = match tab {
                DevicesTab::Mine => format!("{}  ({})", tab.label().to_ascii_uppercase(), app.devices.len()),
                DevicesTab::Catalog => format!("{}  ({})", tab.label().to_ascii_uppercase(), catalog::catalog_count()),
            };
            if ui.add(egui::Button::new(RichText::new(label_text).size(11.5).strong().color(fg)).fill(fill).stroke(stroke).corner_radius(14).min_size(egui::vec2(160.0, 28.0))).clicked() && !selected {
                app.devices_tab = tab;
            }
        }
    });
    ui.add_space(10.0);

    let mut open_key: Option<String> = None;
    let mut push_key: Option<String> = None;

    match app.devices_tab {
        DevicesTab::Mine => {
            let detected = app.devices.len();
            if detected == 0 {
                banner(
                    ui,
                    AMBER,
                    "No Razer device found.",
                    "Connect a Razer device with a USB data cable, then press Rescan HID. The scan is read-only.",
                );
            } else {
                banner(
                    ui,
                    CYAN,
                    &format!("{} detected device family group(s).", detected),
                    "My Devices lists only Razer hardware found by the read-only HID scan. The Device Catalog tab is reference information.",
                );
            }
            ui.add_space(10.0);
            let devices = app.devices.clone();
            if devices.is_empty() {
                empty_state(
                    ui,
                    "No Razer device found",
                    "Check the USB cable and device power, then press Rescan HID.",
                );
            }
            let gap = 12.0;
            let cols: usize = if ui.available_width() > 980.0 { 2 } else { 1 };
            let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            for row in devices.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for dev in row {
                        let spec = &dev.spec;
                        let settings = app.data.settings_for_device_ref(&dev.key, spec);
                        let display_name = settings.display_name(spec).to_string();
                        let colors = quick_frame(spec, &settings.lighting.effect, settings.lighting.brightness, app.anim_time);
                        let push_reason = app.lighting_push_disable_reason(&dev.key, spec, &settings.lighting.effect, settings.lighting.enabled);
                        let (label, col) = origin_label(dev.origin);
                        ui.vertical(|ui|                         {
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
                                        badge(ui, label, col);
                                    });
                                });
                                ui.horizontal(|ui| {
                                    tiny_tag(ui, spec.pid_label().as_str(), CYAN);
                                    ui.label(RichText::new(format!("Â· {} Â· {}", spec.category.label(), settings.lighting.effect.kind.label())).size(11.5).color(MUTED));
                                    if let Some((pct, charging)) = dev.battery {
                                        ui.label(RichText::new(format!("Â· battery {pct}%{}", if charging { "  +" } else { "" })).size(11.5).color(AMBER));
                                    }
                                });
                                ui.add_space(4.0);
                                let mesh_h = match spec.layout {
                                    LayoutKind::Keyboard => 112.0,
                                    LayoutKind::Mousepad | LayoutKind::HeadsetRing => 120.0,
                                    _ => 100.0,
                                };
                                mesh_preview(ui, spec.layout, &colors, egui::vec2(ui.available_width(), mesh_h));
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                                    for (tag, tc) in cap_badges(&spec.capabilities).into_iter().take(6) {
                                        badge(ui, tag, tc);
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if primary_button(ui, "Open device").clicked() {
                                        open_key = Some(dev.key.clone());
                                    }
                                    if secondary_button_with(ui, "Push lighting", push_reason.is_none(), push_reason.as_deref().unwrap_or("")).clicked() {
                                        push_key = Some(dev.key.clone());
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let zones = spec.mesh_zones();
                                        let iface_note = format!("{zones} zones Â· {} HID path(s)", dev.interfaces.len());
                                        ui.label(RichText::new(iface_note).size(10.5).color(MUTED));
                                    });
                                });
                                if let Some(reason) = &push_reason {
                                    ui.label(RichText::new(format!("Push lighting is off: {reason}")).size(10.5).color(AMBER));
                                }
                            });
                        });
                    }
                });
                ui.add_space(gap);
            }
        }
        DevicesTab::Catalog => {
            let mut search = app.catalog_search.clone();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("SEARCH").size(10.0).strong().color(MUTED));
                if ui.add(egui::TextEdit::singleline(&mut search).hint_text("Name or PID, e.g. Basilisk or 028D").desired_width(320.0)).changed() {
                    app.catalog_search = search.clone();
                }
                ui.label(RichText::new("Â·").size(12.0).color(BORDER));
                let mut cat = app.catalog_category;
                if ui.add(egui::Button::new(RichText::new("All").size(12.0).color(if cat.is_none() { ACCENT } else { TEXT_DIM })).fill(if cat.is_none() { Color32::from_rgb(17, 45, 34) } else { SURFACE_2 }).stroke(Stroke::new(1.0_f32, if cat.is_none() { ACCENT } else { BORDER })).corner_radius(7)).clicked() {
                    app.catalog_category = None;
                }
                for c in DeviceCategory::all() {
                    let selected = cat == Some(c);
                    if ui.add(egui::Button::new(RichText::new(c.label()).size(12.0).color(if selected { ACCENT } else { TEXT_DIM })).fill(if selected { Color32::from_rgb(17, 45, 34) } else { SURFACE_2 }).stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER })).corner_radius(7)).clicked() {
                        cat = Some(c);
                        app.catalog_category = Some(c);
                    }
                }
                let _ = cat;
            });
            let results = catalog::search(&app.catalog_search, app.catalog_category);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(note(ui, &format!("{} model(s) found. Catalog facts are read-only reference; a model appears in My Devices when the HID scan finds it.", results.len())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, "CATALOG FACTS Â· OPENRAZER TABLES + RAZER MANIFEST", MUTED);
                });
            });
            ui.add_space(6.0);
            let entries: Vec<(String, u16, DeviceCategory, bool)> = results
                .iter()
                .take(60)
                .map(|e| {
                    let pid = catalog::parse_pid(&e.pid).unwrap_or(0);
                    (catalog::tidy_name(&e.name), pid, DeviceCategory::from_catalog_str(&e.category), app.devices.iter().any(|d| d.spec.pid == pid))
                })
                .collect();
            if entries.is_empty() {
                empty_state(ui, "No matching models", "Try a shorter search or clear the category filter.");
            }
            let gap = 10.0;
            let cols: usize = if ui.available_width() > 950.0 { 2 } else { 1 };
            let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            for row in entries.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for (name, pid, cat, already) in row {
                        ui.vertical(|ui| {
                            ui.set_width(card_w);
                        Frame::new()
                            .fill(SURFACE)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 32)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width(card_w - 24.0);
                                ui.horizontal(|ui| {
                                    badge(ui, cat.tag(), CYAN);
                                    ui.vertical(|ui| {
                                        ui.add(egui::Label::new(RichText::new(name).size(12.5).strong().color(TEXT)).truncate());
                                        ui.label(RichText::new(format!("{} Â· 0x{:04X}", cat.label(), pid)).size(10.5).color(MUTED).monospace());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if *already {
                                            badge(ui, "IN MY DEVICES", MUTED);
                                        }
                                    });
                                });
                            });
                        });
                    }
                });
                ui.add_space(gap);
            }
            if results.len() > 60 {
                ui.label(note(ui, &format!("Showing the first 60 of {} models. Refine the search to narrow the list.", results.len())));
            }
        }
    }

    if rescan {
        app.rescan();
    }
    if let Some(key) = open_key {
        app.open_device(&key);
    }
    if let Some(key) = push_key {
        app.push_lighting_key(&key);
    }
}

// ---------------------------------------------------------------------------
// Detail view
// ---------------------------------------------------------------------------

fn detail_ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let Some(mut dev) = app.selected_runtime().cloned() else { return };
    let key = dev.key.clone();
    let spec = dev.spec.clone();
    let header_name = app.data.device_display_name(&key, &spec);
    let mut back = false;
    let mut query = false;
    let mut push = false;
    let mut battery_read = false;
    let header_push_reason = {
        let s = app.data.settings_for_device_ref(&key, &spec);
        app.lighting_push_disable_reason(&key, &spec, &s.lighting.effect, s.lighting.enabled)
    };

    ui.horizontal(|ui| {
        if secondary_button(ui, "<- Back").clicked() {
            back = true;
        }
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(format!("DEVICES / {}", spec.category.label().to_ascii_uppercase())).size(10.0).strong().color(ACCENT));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&header_name).size(24.0).strong().color(TEXT));
                let (ol, oc) = origin_label(dev.origin);
                badge(ui, ol, oc);
                if spec.category.is_audio() {
                    if app.data.settings.audio_guard {
                        badge(ui, "AUDIO GUARD ON", AMBER);
                    } else {
                        badge(ui, "AUDIO DEVICE", CYAN);
                    }
                } else {
                    badge(ui, spec.category.tag(), CYAN);
                }
            });
            ui.label(body(format!("{} Â· {} LED layout Â· {} zones Â· {}", spec.pid_label(), spec.layout.label(), spec.mesh_zones(), spec.catalog_source)));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_button_with(ui, "Push lighting", header_push_reason.is_none(), header_push_reason.as_deref().unwrap_or("")).clicked() {
                push = true;
            }
            if secondary_button(ui, "Query info").clicked() {
                query = true;
            }
            if spec.capabilities.battery && secondary_button(ui, "Read battery").clicked() {
                battery_read = true;
            }
        });
    });
    if let Some(reason) = &header_push_reason {
        ui.label(RichText::new(format!("Push lighting is off: {reason}")).size(11.5).color(AMBER));
    }
    if back {
        app.device_detail = false;
        return;
    }

    ui.add_space(8.0);

    // Interface selector for detected hardware
    if dev.interfaces.len() > 1 {
        let iface_labels: Vec<String> = dev.interfaces.iter().enumerate().map(|(i, path)| match app.engine.interfaces.iter().find(|x| &x.device_path == path) {
            Some(x) => format!(
                "#{} Â· usage 0x{:04X}:0x{:04X} Â· feature {} B Â· out {} B",
                i + 1, x.usage_page, x.usage, x.feature_report_len, x.output_report_len
            ),
            None => format!("#{} Â· {}", i + 1, short_path(path)),
        }).collect();
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(label("HID COLLECTION FOR LIVE WRITES"));
                    let current = dev.selected_interface.min(dev.interfaces.len() - 1);
                    let mut sel = current;
                    ComboBox::from_id_salt("detail_iface").selected_text(iface_labels.get(current).cloned().unwrap_or_default()).width(520.0).show_ui(ui, |ui| {
                        for i in 0..dev.interfaces.len() {
                            ui.selectable_value(&mut sel, i, &iface_labels[i]);
                        }
                    });
                    if sel != current {
                        if let Some(d) = app.device_mut(&key) {
                            d.selected_interface = sel;
                        }
                        dev.selected_interface = sel;
                    }
                });
                ui.add(egui::Label::new(note(ui, "Kraken V4 uses usage page 0xFF14, usage 1 (64-byte reports). 90-byte models use a collection with feature 90 B or more. Synapsis selects the best collection automatically.")).wrap());
            });
        ui.add_space(8.0);
    }

    // Kraken V4: Razer Synapse device layout (device strip + SOUND / ENHANCEMENT / MIC /
    // LIGHTING / POWER / DEMO / INFO). The old tab enum stays for probe-driven tab rules.
    if crate::driver::k64_pid_supported(spec.pid) {
        kraken_detail_ui(app, ui, &key, &spec, &mut dev, &mut query, &mut battery_read);
        finish_detail_actions(app, &key, query, battery_read, push);
        return;
    }

    // Summary hero (non-Kraken models)
    let settings_preview = app.data.settings_for_device_ref(&key, &spec);
    let colors = quick_frame(&spec, &settings_preview.lighting.effect, settings_preview.lighting.brightness, app.anim_time);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mesh_w = (ui.available_width() * 0.46).clamp(300.0, 560.0);
                let mesh_h = match spec.layout {
                    LayoutKind::Keyboard => 160.0,
                    LayoutKind::Mousepad => 170.0,
                    LayoutKind::HeadsetRing => 180.0,
                    _ => 140.0,
                };
                mesh_preview(ui, spec.layout, &colors, egui::vec2(mesh_w, mesh_h));
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let mut shown = 0;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                        for (tag, tc) in cap_badges(&spec.capabilities) {
                            if shown < 14 {
                                badge(ui, tag, tc);
                                shown += 1;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let active = &settings_preview.lighting;
                    ui.label(RichText::new(format!("{} Â· {}% brightness", active.effect.kind.label(), active.brightness)).size(13.0).strong().color(TEXT));
                    let dpi = settings_preview.performance.dpi_stages.get(settings_preview.performance.active_dpi_stage).copied().unwrap_or(1600);
                    ui.label(body(format!(
                        "{}{}{}",
                        if spec.capabilities.dpi { format!("{} DPI Â· ", dpi) } else { String::new() },
                        if spec.capabilities.polling_rates.is_empty() { String::new() } else { format!("{} Hz polling Â· ", settings_preview.performance.polling_rate) },
                        format!("{} control(s) mapped", settings_preview.controls.len())
                    )));
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "UNTESTED ON HARDWARE", AMBER);
                        ui.label(note(ui, "90-byte protocol from public OpenRazer facts. Only the Kraken V4 is tested live on this PC."));
                    });
                    if let Some(fw) = dev.firmware {
                        ui.label(note(ui, &format!("Firmware {}.{}.{}.{} Â· serial {}", fw.0, fw.1, fw.2, fw.3, dev.serial.clone().unwrap_or_default())));
                    }
                    if let Some((pct, charging)) = dev.battery {
                        ui.label(RichText::new(format!("Battery {pct}%{}", if charging { " Â· charging" } else { "" })).size(12.5).strong().color(if pct < 20 { RED } else { ACCENT }));
                    }
                    ui.label(note(ui, &format!("Detected device Â· {} HID collection(s) Â· TX ID 0x{:02X}", dev.interfaces.len(), app.engine.tx_for(spec.pid))));
                });
            });
        });

    ui.add_space(8.0);

    let probe = app.device(&key).and_then(|d| d.probe.clone());
    let visible_tabs = super::visible_detail_tabs_with_probe(&spec, probe.as_ref());
    if !visible_tabs.contains(&app.device_tab) {
        app.device_tab = visible_tabs.first().copied().unwrap_or(DeviceDetailTab::Lighting);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        for tab in visible_tabs {
            let selected = app.device_tab == tab;
            let (fill, fg) = if selected { (ACCENT, DARK_TEXT) } else { (Color32::TRANSPARENT, Color32::from_rgb(175, 175, 175)) };
            if ui
                .add(
                    egui::Button::new(RichText::new(tab.label().to_ascii_uppercase()).size(11.0).strong().color(fg))
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(14)
                        .min_size(egui::vec2(92.0, 28.0)),
                )
                .clicked()
            {
                app.device_tab = tab;
            }
        }
    });
    ui.add_space(10.0);

    match app.device_tab {
        DeviceDetailTab::Lighting => lighting_tab(app, ui, &key, &spec, &mut dev),
        DeviceDetailTab::Performance => performance_tab(app, ui, &key, &spec),
        DeviceDetailTab::Controls => controls_tab(app, ui, &key, &spec),
        DeviceDetailTab::Audio => audio_tab(app, ui, &key, &spec),
        DeviceDetailTab::Mic => mic_tab(app, ui, &key, &spec),
        DeviceDetailTab::Info => info_tab(app, ui, &key, &spec, &mut dev, &mut query, &mut battery_read),
    }
    let _ = &mut dev;

    finish_detail_actions(app, &key, query, battery_read, push);
}

fn finish_detail_actions(app: &mut SynapsisApp, key: &str, query: bool, battery_read: bool, push: bool) {
    if query {
        match app.query_info_key(key) {
            Ok(info) => {
                if let Some(d) = app.device_mut(key) {
                    d.firmware = Some(info.firmware);
                    d.serial = Some(info.serial.clone());
                    d.device_mode = Some(info.device_mode);
                }
                app.ok(format!("Info read: firmware {}.{}.{}.{}, serial {}.", info.firmware.0, info.firmware.1, info.firmware.2, info.firmware.3, info.serial));
            }
            Err(err) => app.err(err),
        }
    }
    if battery_read {
        match app.query_battery_key(key) {
            Ok((pct, charging)) => {
                if let Some(d) = app.device_mut(key) {
                    d.battery = Some((pct, charging));
                }
                app.ok(format!("Battery {pct}%{}.", if charging { ", charging" } else { "" }));
            }
            Err(err) => app.err(err),
        }
    }
    if push {
        app.push_lighting_key(key);
    }
}

// Kraken V4 device strip and sub-views: SOUND, ENHANCEMENT, MIC, LIGHTING, POWER, DEMO, INFO.
fn kraken_detail_ui(
    app: &mut SynapsisApp,
    ui: &mut egui::Ui,
    key: &str,
    spec: &DeviceSpec,
    dev: &mut RuntimeDevice,
    query: &mut bool,
    battery_read: &mut bool,
) {
    let sub_id = egui::Id::new(("kraken_sub", key));
    let mut sub: u8 = ui.memory_mut(|m| m.data.get_temp::<u8>(sub_id)).unwrap_or(0);
    if !matches!(app.device_tab, DeviceDetailTab::Audio | DeviceDetailTab::Mic | DeviceDetailTab::Lighting | DeviceDetailTab::Info) {
        app.device_tab = DeviceDetailTab::Audio;
        sub = 0;
    }
    let tabs: [(&str, u8); 7] = [
        ("SOUND", 0),
        ("ENHANCEMENT", 1),
        ("MIC", 2),
        ("LIGHTING", 3),
        ("POWER", 4),
        ("DEMO", 5),
        ("INFO", 6),
    ];
    let active: u8 = match app.device_tab {
        DeviceDetailTab::Audio => sub,
        DeviceDetailTab::Mic => 2,
        DeviceDetailTab::Lighting => 3,
        DeviceDetailTab::Info => 6,
        _ => 0,
    };
    let profile_name = app.data.active_profile().name.clone();
    let mut clicked: Option<u8> = None;
    Frame::new()
        .fill(Color32::from_rgb(24, 24, 24))
        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Profile block
                let (mark, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                let c = mark.center();
                ui.painter().circle_filled(c, 12.0, Color32::from_rgb(35, 35, 35));
                ui.painter().circle_stroke(c, 11.0, Stroke::new(1.5_f32, ACCENT));
                let initial = profile_name.chars().next().unwrap_or('D').to_ascii_uppercase().to_string();
                ui.painter().text(c, egui::Align2::CENTER_CENTER, initial, egui::FontId::proportional(11.0), TEXT);
                ui.label(RichText::new(&profile_name).size(12.5).strong().color(TEXT));
                ui.label(RichText::new("...").size(12.0).color(MUTED));
                ui.add_space(14.0);
                for (name, idx) in tabs {
                    let selected = active == idx;
                    let (fill, fg) = if selected { (ACCENT, DARK_TEXT) } else { (Color32::TRANSPARENT, Color32::from_rgb(175, 175, 175)) };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(name).size(10.5).strong().color(fg))
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(14)
                                .min_size(egui::vec2(72.0, 26.0)),
                        )
                        .clicked()
                        && !selected
                    {
                        clicked = Some(idx);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((pct, charging)) = dev.battery {
                        ui.label(RichText::new(format!("{pct} %{}", if charging { " +" } else { "" })).size(12.0).strong().color(if pct < 20 { RED } else { ACCENT }));
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 10.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, MUTED), egui::StrokeKind::Inside);
                        p.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 2.0), egui::vec2((rect.width() - 4.0) * pct as f32 / 100.0, rect.height() - 4.0)), CornerRadius::same(1), ACCENT);
                        help_dot(ui, "Battery level read from the headset");
                    }
                });
            });
        });
    if let Some(idx) = clicked {
        match idx {
            0 => {
                app.device_tab = DeviceDetailTab::Audio;
                sub = 0;
            }
            1 => {
                app.device_tab = DeviceDetailTab::Audio;
                sub = 1;
            }
            2 => app.device_tab = DeviceDetailTab::Mic,
            3 => app.device_tab = DeviceDetailTab::Lighting,
            4 => {
                app.device_tab = DeviceDetailTab::Audio;
                sub = 4;
            }
            5 => {
                app.device_tab = DeviceDetailTab::Audio;
                sub = 5;
            }
            6 => app.device_tab = DeviceDetailTab::Info,
            _ => {}
        }
    }
    ui.memory_mut(|m| m.data.insert_temp(sub_id, sub));
    ui.add_space(12.0);

    match app.device_tab {
        DeviceDetailTab::Audio => match sub {
            1 => enhancement_view(app, ui, key, spec),
            4 => power_view(app, ui, key, spec),
            5 => demo_view(app, ui, key, spec),
            _ => sound_view(app, ui, key, spec),
        },
        DeviceDetailTab::Mic => mic_tab(app, ui, key, spec),
        DeviceDetailTab::Lighting => {
            let locked = app.chroma_apps.first().is_some();
            ui.add_enabled_ui(!locked, |ui| {
                lighting_tab(app, ui, key, spec, dev);
            });
        }
        DeviceDetailTab::Info => info_tab(app, ui, key, spec, dev, query, battery_read),
        _ => sound_view(app, ui, key, spec),
    }
}
fn short_path(path: &str) -> String {
    let tail = path.rsplit('#').next().unwrap_or(path);
    if path.len() > 60 {
        format!("â€¦{}", &path[path.len().saturating_sub(56)..])
    } else {
        tail.to_string()
    }
}

// ---------------------------------------------------------------------------
// Detail tabs
// ---------------------------------------------------------------------------

fn tab_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(18))
        .show(ui, add);
}

fn lighting_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec, _dev: &mut RuntimeDevice) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut push = false;
    let mut open_effects = false;
    let mut reset = false;
    let push_reason = app.lighting_push_disable_reason(key, spec, &settings.lighting.effect, settings.lighting.enabled);

    let total = ui.available_width();
    let left_w = (total * 0.40).max(340.0).min(total - 420.0);
    let right_w = (total - left_w - 14.0).max(380.0);
    let time = app.anim_time;
    let k64 = crate::driver::k64_pid_supported(spec.pid);

    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            // BRIGHTNESS card: green heading, toggle, value box slider 0..100.
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "BRIGHTNESS", "Brightness of the device LEDs in this profile.");
                let mut enabled = settings.lighting.enabled;
                if razer_toggle(ui, &mut enabled, "Lighting on") {
                    settings.lighting.enabled = enabled;
                    changed = true;
                }
                ui.add_space(6.0);
                let mut br = settings.lighting.brightness as f32;
                if razer_slider(ui, &mut br, 0.0, 100.0, ui.available_width(), "0", "100", 0) {
                    settings.lighting.brightness = br.round().clamp(0.0, 100.0) as u8;
                    changed = true;
                }
                ui.label(body("Tune the active profile's lighting for this device. The preview updates as you edit; nothing is sent until you press Push lighting."));
                ui.label(note(ui, &format!("{} Â· {} LEDs Â· {} hardware zone(s)", spec.name, spec.mesh_zones(), spec.capabilities.zones)));
            });
            ui.add_space(12.0);
            if k64 {
                // SWITCH OFF LIGHTING: this build has no sleep-lighting or idle-dim command for
                // Kraken V4, so the row is left out (no dead control).
            } else {
                card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 40.0);
                    card_heading_row(ui, "SWITCH OFF LIGHTING", "Profile only: this build sends no idle-dim or sleep-lighting command.");
                    ui.label(RichText::new("Profile only: this build sends no idle-dim or sleep-lighting command. Controls are disabled.").size(11.0).color(AMBER));
                    ui.add_enabled_ui(false, |ui| {
                        let mut idle = settings.lighting.idle_dim_seconds as u32;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Dim after").size(12.0).color(TEXT_DIM));
                            let idle_reason = "Profile only: this build sends no idle-dim or sleep-lighting command.";
                            if ui.add(egui::DragValue::new(&mut idle).range(0..=3600).suffix(" s").speed(5)).on_disabled_hover_text(idle_reason).changed() {
                                settings.lighting.idle_dim_seconds = idle as u16;
                                changed = true;
                            }
                            ui.label(RichText::new("to").size(12.0).color(MUTED));
                            let mut dim = settings.lighting.dim_brightness as u32;
                            if ui.add(egui::DragValue::new(&mut dim).range(0..=100).suffix("%")).on_disabled_hover_text(idle_reason).changed() {
                                settings.lighting.dim_brightness = dim as u8;
                                changed = true;
                            }
                        });
                        if ui.checkbox(&mut settings.lighting.sleep_on_display_off, "Turn lighting off when the display sleeps").on_disabled_hover_text("Profile only: this build sends no idle-dim or sleep-lighting command.").changed() {
                            changed = true;
                        }
                    });
                });
                ui.add_space(12.0);
            }
            // On-device preview card.
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "PREVIEW", "Preview of the active effect on the device mesh.");
                let frame = quick_frame(spec, &settings.lighting.effect, settings.lighting.brightness, time);
                let h = match spec.layout {
                    LayoutKind::Keyboard => 150.0,
                    LayoutKind::HeadsetRing | LayoutKind::Mousepad => 170.0,
                    _ => 140.0,
                };
                mesh_preview(ui, spec.layout, &frame, egui::vec2(ui.available_width(), h));
                ui.label(note(ui, &format!("{} LEDs Â· {} hardware zone(s) Â· {}% brightness", spec.mesh_zones(), spec.capabilities.zones, settings.lighting.brightness)));
            });
        });

        ui.add_space(14.0);

        ui.vertical(|ui| {
            ui.set_width(right_w);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                card_heading_row(ui, "EFFECTS", "Choose the lighting effect and tune its colours and speed.");
                ui.label(body("Select the Chroma effect. The preview updates as you edit; nothing is sent until you press Push lighting."));
                ui.add_space(4.0);
                if k64 {
                    badge(ui, "KRAKEN 64-BYTE PROTOCOL", CYAN);
                } else if driver::is_keyboard_or_mouse(spec) {
                    match driver::device_facts(spec).and_then(|f| f.lighting) {
                        Some(l) if l.extended => {
                            badge(ui, "EXTENDED MATRIX", CYAN);
                        }
                        Some(_) => {
                            badge(ui, "STANDARD MATRIX", MUTED);
                        }
                        None => {
                            badge(ui, "NO CONFIRMED LIGHTING COMMAND", AMBER);
                        }
                    }
                } else {
                    let ext = driver::uses_extended_matrix(spec);
                    badge(ui, if ext { "EXTENDED MATRIX" } else { "STANDARD MATRIX" }, if ext { CYAN } else { MUTED });
                }
                ui.add_space(6.0);

                ui.label(label("EFFECT"));
                let old_kind = settings.lighting.effect.kind;
                let mut kind = old_kind;
                ComboBox::from_id_salt("detail_effect_kind").selected_text(RichText::new(kind.label()).size(12.5).color(TEXT)).width(ui.available_width()).show_ui(ui, |ui| {
                    for k in EffectKind::all_studio() {
                        ui.selectable_value(&mut kind, k, format!("{}  -  {}", k.label(), k.tagline()));
                    }
                });
                if kind != old_kind {
                    let brightness = settings.lighting.brightness;
                    settings.lighting.effect = EffectSpec::preset(kind);
                    settings.lighting.enabled = true;
                    settings.lighting.brightness = brightness;
                    changed = true;
                }
                ui.label(note(ui, settings.lighting.effect.kind.tagline()));
                ui.add_space(6.0);

                let fx = &mut settings.lighting.effect;
                let k = fx.kind;
                if !matches!(k, EffectKind::Off | EffectKind::Spectrum | EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph | EffectKind::Fire | EffectKind::Ripple | EffectKind::Wheel) {
                    ui.horizontal(|ui| {
                        ui.label(label("PRIMARY"));
                        if ui.color_edit_button_srgb(&mut fx.params.color1).changed() {
                            changed = true;
                        }
                        if matches!(k, EffectKind::Breathing | EffectKind::Starlight) {
                            if ui.checkbox(&mut fx.params.two_colors, "Two colours").changed() {
                                changed = true;
                            }
                            if k == EffectKind::Breathing && ui.checkbox(&mut fx.params.random_color, "Random").changed() {
                                changed = true;
                            }
                        }
                        if fx.params.two_colors || matches!(k, EffectKind::Reactive) {
                            let second = if k == EffectKind::Reactive { &mut fx.params.color2 } else { &mut fx.params.color2 };
                            if ui.color_edit_button_srgb(second).changed() {
                                changed = true;
                            }
                        }
                    });
                }
                if matches!(k, EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph | EffectKind::Ripple | EffectKind::Fire | EffectKind::Starlight) {
                    ui.horizontal(|ui| {
                        ui.label(label("COLOURS"));
                        if ui.color_edit_button_srgb(&mut fx.params.color1).changed() {
                            changed = true;
                        }
                        if k != EffectKind::Starlight || fx.params.two_colors {
                            if ui.color_edit_button_srgb(&mut fx.params.color2).changed() {
                                changed = true;
                            }
                        }
                    });
                }
                if k64 {
                    let text = if k == EffectKind::Off {
                        "Off sends a dark frame."
                    } else if k == EffectKind::Static {
                        "Kraken V4 shows Static as one direct 9-LED colour frame. It does not move."
                    } else {
                        "Kraken V4: Push sends frame #0, then streams fresh 9-LED frames from the app at 25 fps (one every 40 ms) on the held session, including Wave, while you stay on Devices or Chroma Effects. The stream stops when the effect or a setting changes, you leave the page, or the app closes."
                    };
                    ui.label(note(ui, text));
                }
                match k {
                    EffectKind::Wave | EffectKind::Wheel => {
                        ui.label(label("DIRECTION"));
                        let mut dir = fx.params.direction;
                        if choice_chips(ui, &mut dir, &[
                            (WaveDirection::LeftToRight, "Left -> right"),
                            (WaveDirection::RightToLeft, "Right -> left"),
                        ]) {
                            fx.params.direction = dir;
                            changed = true;
                        }
                    }
                    EffectKind::Reactive => {
                        ui.label(label("FADE LENGTH"));
                        let mut mode = fx.params.reactive_mode;
                        if choice_chips(ui, &mut mode, &[
                            (ReactiveMode::Short, "Short"),
                            (ReactiveMode::Medium, "Medium"),
                            (ReactiveMode::Long, "Long"),
                        ]) {
                            fx.params.reactive_mode = mode;
                            changed = true;
                        }
                    }
                    _ => {}
                }
                if !matches!(k, EffectKind::Off | EffectKind::Static | EffectKind::Spectrum | EffectKind::Wheel | EffectKind::Reactive) {
                    ui.label(label("SPEED"));
                    let mut speed = fx.params.speed as f64;
                    if ui.add(egui::Slider::new(&mut speed, 0.2..=3.0)).changed() {
                        fx.params.speed = speed as f32;
                        changed = true;
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button_with(ui, "Push lighting", push_reason.is_none(), push_reason.as_deref().unwrap_or("")).clicked() {
                        push = true;
                    }
                    if secondary_button(ui, "LAUNCH CHROMA STUDIO").clicked() {
                        open_effects = true;
                    }
                    if ghost_button(ui, "Reset effect").clicked() {
                        reset = true;
                    }
                });
                if let Some(reason) = &push_reason {
                    ui.label(RichText::new(format!("Push lighting is off: {reason}")).size(11.5).color(AMBER));
                }
                if let Some(app_in_use) = app.chroma_apps.first() {
                    ui.add_space(6.0);
                    divider(ui);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("App in use: {} (Chroma Apps)", app_in_use.name)).size(12.0).color(TEXT_DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            help_dot(ui, "A Chroma SDK app is controlling lighting now. Synapsis lighting controls are paused until it stops.");
                        });
                    });
                }
                ui.add_space(6.0);
                divider(ui);
                ui.label(label("WHAT GETS SENT"));
                let extended = driver::uses_extended_matrix(spec);
                let kb_mouse = driver::is_keyboard_or_mouse(spec);
                let facts = driver::device_facts(spec);
                let text = if kb_mouse && facts.and_then(|f| f.lighting).is_none() {
                    format!(
                        "No lighting report is sent for {}: OpenRazer lists no whole-device lighting command for this model in this build. A push returns a clear message and sends nothing.",
                        spec.name
                    )
                } else if k == EffectKind::Off || !settings.lighting.enabled {
                    if kb_mouse && facts.map(|f| f.effects & driver::openrazer_facts::FX_OFF == 0).unwrap_or(false) {
                        format!("OpenRazer lists no lighting-off command for {}. A push returns a clear message and sends nothing.", spec.name)
                    } else {
                        "Lighting-off report; the device LEDs go dark for this profile.".to_string()
                    }
                } else if k64 {
                    if k == EffectKind::Static {
                        "Kraken V4 64-byte protocol: one direct 9-LED RGB frame (class 0x0F, id 0x03), then the static effect (0xC0, mode 0x01) and brightness (0xC1) on vendor collection 0xFF14. Static does not move. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8) to take host control.".to_string()
                    } else {
                        "Kraken V4 64-byte protocol: direct 9-LED RGB frame (class 0x0F, id 0x03, fresh sequence each frame) streamed every 40 ms (25 fps) on the held session, after frame #0 selects the static effect (0xC0, mode 0x01) and brightness (0xC1) on vendor collection 0xFF14. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8). The stream stops when the effect or a setting changes, you leave the lighting page, or the app closes.".to_string()
                    }
                } else if kb_mouse && facts.map(|f| f.effects & driver::effect_bit(k) == 0).unwrap_or(false) {
                    if k.is_software_rendered() {
                        format!("OpenRazer lists no static base colour command for software effects on {}. A push sends nothing.", spec.name)
                    } else {
                        format!("OpenRazer lists no {} effect command for {}. A push sends nothing.", k.label(), spec.name)
                    }
                } else if k.is_software_rendered() {
                    if kb_mouse {
                        "Software effect: preview only. Per-key frames are not sent (the preview grid is not the model's real key map); the first colour is sent as a static base colour, then brightness.".to_string()
                    } else if extended {
                        "Software effect: one extended custom-frame row (class 0x0F, id 0x03) for the device zones, then 100% brightness.".to_string()
                    } else {
                        "Software effect on a standard-matrix device: a static base colour (class 0x03, id 0x0A) from the effect, then brightness.".to_string()
                    }
                } else if extended {
                    let led = facts
                        .and_then(|f| f.lighting)
                        .map(|l| l.led_id)
                        .unwrap_or(if matches!(spec.category, DeviceCategory::Keyboard | DeviceCategory::Keypad) { 5 } else { 0 });
                    format!(
                        "Extended-matrix effect command (class 0x0F, id 0x02, varstore 1, LED {led}, tx 0x{:02X}) for {}, then brightness.",
                        driver::auto_transaction_id(spec.pid),
                        k.label()
                    )
                } else {
                    format!("Standard-matrix effect command (class 0x03, id 0x0A) for {}, then brightness (class 0x03, id 0x03, backlight LED 5).", k.label())
                };
                ui.label(RichText::new(text).size(11.5).color(TEXT_DIM));
                if !k64 {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "UNTESTED ON HARDWARE", AMBER);
                        ui.label(note(ui, "Frames follow public OpenRazer tables. No keyboard or mouse lighting write has been checked on live hardware here yet."));
                    });
                }
                ui.add_space(6.0);
                let status_path = app.interface_for(key).map(|i| i.device_path);
                if let Some(status) = app.engine.kraken_stream_status_for(spec.pid, status_path.as_deref()) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(status).size(11.5).strong().color(ACCENT));
                }
                let interface = app.interface_for(key);
                let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
                ui.label(note(ui, if interface.is_some() && live { "Live mode: Push sends HID reports to the selected interface." } else if interface.is_some() { "Live HID transport is unavailable on this OS." } else { "No HID interface path is selected for this device; nothing can be sent." }));
            });
        });
    });

    if reset {
        let brightness = settings.lighting.brightness;
        settings.lighting.effect = EffectSpec::preset(settings.lighting.effect.kind);
        settings.lighting.enabled = true;
        settings.lighting.brightness = brightness;
        changed = true;
        app.info("Effect parameters reset to defaults.");
    }
    if changed {
        let iface_path = app.interface_for(key).map(|i| i.device_path);
        app.engine.stop_kraken_stream_for(spec.pid, iface_path.as_deref(), "effect settings changed");
        let slot = app.data.settings_for_device(key, spec);
        slot.lighting = settings.lighting.clone();
        app.dirty();
    }
    if open_effects {
        app.effects_target = key.to_string();
        app.effects_selected = settings.lighting.effect.kind;
        app.navigate(Page::Effects);
    }
    if push {
        app.push_lighting_key(key);
    }
}
fn performance_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    if crate::driver::k64_pid_supported(spec.pid) {
        let wireless = spec.capabilities.wireless;
        tab_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(h2("Performance"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, "NOT SUPPORTED ON KRAKEN V4", AMBER);
                });
            });
            banner(ui, AMBER, "No DPI, polling or power commands for Kraken V4.", if wireless {
                "The Kraken V4 64-byte HID protocol in this build has no published DPI, polling, game-mode or power command, so no controls are shown. The real wireless sleep timeout (0xAC) is on the SOUND tab (POWER section)."
            } else {
                "The Kraken V4 64-byte HID protocol in this build has no published DPI, polling, game-mode or power command, so no controls are shown. The wired headset has no wireless timeout."
            });
        });
        return;
    }
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut push = false;
    let mut reset = false;
    let mut read_dpi = false;
    let mut read_stages = false;
    let mut read_polling = false;
    let push_reason = app.performance_push_disable_reason(key, spec);
    let caps = &spec.capabilities;
    let perf = &mut settings.performance;

    tab_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(h2("Performance"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button_with(ui, "Push performance", push_reason.is_none(), push_reason.as_deref().unwrap_or("")).clicked() {
                    push = true;
                }
                if ghost_button(ui, "Reset").clicked() {
                    reset = true;
                }
            });
        });
        ui.label(body(if crate::driver::k64_pid_supported(spec.pid) {
            "Kraken V4 performance fields stay in the profile. This build sends no DPI, polling or power commands to it."
        } else {
            "DPI, polling and power settings have wire commands. Feature switches without a published command are disabled below and say why."
        }));
        if let Some(reason) = &push_reason {
            ui.label(RichText::new(format!("Push performance is off: {reason}")).size(11.5).color(AMBER));
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            badge(ui, "UNTESTED ON HARDWARE", AMBER);
            ui.label(note(ui, "DPI, polling and power frames follow public OpenRazer facts. No mouse or keyboard has been tested live on this PC yet."));
        });
        ui.add_space(4.0);
        // Read-only device queries: GET reports only, nothing is written to the device.
        ui.horizontal_wrapped(|ui| {
            ui.label(label("READ FROM DEVICE"));
            if caps.dpi && secondary_button(ui, "Read DPI").clicked() {
                read_dpi = true;
            }
            if caps.dpi && secondary_button(ui, "Read DPI stages").clicked() {
                read_stages = true;
            }
            if !caps.polling_rates.is_empty() && secondary_button(ui, "Read polling rate").clicked() {
                read_polling = true;
            }
            if !caps.dpi && caps.polling_rates.is_empty() {
                ui.label(note(ui, "This device lists no DPI or polling query."));
            }
        });
        ui.label(note(ui, "Read buttons send GET queries only and change nothing. Values shown come from the device reply."));
        ui.add_space(4.0);
        divider(ui);

        // DPI
        if caps.dpi {
            ui.label(h3("DPI stages"));
            let active_dpi = perf.dpi_stages.get(perf.active_dpi_stage).copied().unwrap_or(1600);
            ui.label(RichText::new(format!("Active sensitivity: {active_dpi} DPI")).size(13.0).strong().color(ACCENT));
            let mut remove_stage: Option<usize> = None;
            let mut make_active: Option<usize> = None;
            let stage_count = perf.dpi_stages.len();
            for (i, dpi) in perf.dpi_stages.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Stage {}", i + 1)).size(12.0).color(MUTED));
                    if ui.add(egui::DragValue::new(dpi).range(100..=50_000).speed(10).suffix(" DPI")).changed() {
                        changed = true;
                    }
                    if perf.active_dpi_stage == i {
                        badge(ui, "ACTIVE", ACCENT);
                    } else if ui.add(egui::Button::new(RichText::new("Set active").size(11.5).color(TEXT_DIM)).fill(SURFACE_2).stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(7)).clicked() {
                        make_active = Some(i);
                    }
                    if stage_count > 1 && ui.add(egui::Button::new(RichText::new("Remove").size(11.5).color(RED)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked() {
                        remove_stage = Some(i);
                    }
                });
            }
            if let Some(i) = remove_stage {
                perf.dpi_stages.remove(i);
                perf.active_dpi_stage = perf.active_dpi_stage.min(perf.dpi_stages.len().saturating_sub(1));
                changed = true;
            }
            if let Some(i) = make_active {
                perf.active_dpi_stage = i;
                changed = true;
            }
            if perf.dpi_stages.len() < 5 && secondary_button(ui, "+ Add stage").clicked() {
                let last = perf.dpi_stages.last().copied().unwrap_or(1600);
                perf.dpi_stages.push((last * 2).min(50_000));
                changed = true;
            }
            ui.add_space(4.0);
        } else {
            ui.label(note(ui, if driver::is_keyboard_or_mouse(spec) { "OpenRazer lists no DPI command for this model." } else { "This device does not list DPI control in the catalog." }));
        }

        divider(ui);

        // Polling
        ui.label(h3("Polling rate"));
        if caps.polling_rates.is_empty() {
            ui.label(note(ui, "No polling-rate options are listed for this device."));
        } else {
            let mut sel = perf.polling_rate;
            ui.horizontal_wrapped(|ui| {
                for rate in &caps.polling_rates {
                    let selected = *rate == perf.polling_rate;
                    let (fill, stroke, fg) = if selected {
                        (Color32::from_rgb(21, 66, 46), Stroke::new(1.0_f32, ACCENT), ACCENT)
                    } else {
                        (SURFACE_2, Stroke::new(1.0_f32, BORDER), TEXT_DIM)
                    };
                    if ui.add(egui::Button::new(RichText::new(format!("{rate} Hz")).size(12.0).strong().color(fg)).fill(fill).stroke(stroke).corner_radius(7)).clicked() {
                        sel = *rate;
                    }
                }
            });
            if sel != perf.polling_rate {
                perf.polling_rate = sel;
                changed = true;
            }
            if driver::is_keyboard_or_mouse(spec) && driver::device_facts(spec).and_then(|f| f.poll).is_none() {
                ui.label(note(ui, "OpenRazer lists no polling-rate command for this model; the rate stays in the profile."));
            } else if driver::uses_high_polling(spec) {
                ui.label(note(ui, "OpenRazer uses the HyperPolling command (class 0x00, id 0x40) for every rate on this model."));
            } else if driver::is_keyboard_or_mouse(spec) {
                ui.label(note(ui, "OpenRazer uses the standard polling command (class 0x00, id 0x05) for 125, 500 or 1000 Hz on this model."));
            } else {
                ui.label(note(ui, "This model uses the standard polling command (class 0x00, id 0x05) for 125, 500 or 1000 Hz."));
            }
        }
        ui.add_space(4.0);
        divider(ui);

        // Mouse surface and scroll
        ui.label(h3("Sensor and scroll"));
        if spec.category == DeviceCategory::Mouse {
            ui.label(RichText::new("Profile only: this build sends no lift-off, surface, acceleration, Smart Reel or scroll-mode command. Controls are disabled.").size(11.0).color(AMBER));
            ui.add_enabled_ui(false, |ui| {
                ui.columns(2, |cols| {
                    cols[0].horizontal(|ui| {
                        ui.label(label("LIFT-OFF"));
                        if ui.add(egui::Slider::new(&mut perf.lift_off, 1..=10)).changed() {
                            changed = true;
                        }
                    });
                    cols[1].horizontal(|ui| {
                        ui.label(label("SURFACE"));
                        let mut surf = perf.surface;
                        ComboBox::from_id_salt("detail_surface").selected_text(surf.label()).width(160.0).show_ui(ui, |ui| {
                            for s in SurfaceCalibration::all() {
                                ui.selectable_value(&mut surf, s, s.label());
                            }
                        });
                        if surf != perf.surface {
                            perf.surface = surf;
                            changed = true;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut perf.acceleration, "Mouse acceleration").changed() {
                        changed = true;
                    }
                    if ui.checkbox(&mut perf.smart_reel, "Smart reel (free-spin / tactile auto toggle)").changed() {
                        changed = true;
                    }
                    let mut scroll = perf.scroll_mode;
                    if choice_chips(ui, &mut scroll, &[(ScrollMode::Tactile, "Tactile wheel"), (ScrollMode::FreeSpin, "Free-spin wheel")]) {
                        perf.scroll_mode = scroll;
                        changed = true;
                    }
                });
            });
        } else {
            ui.label(note(ui, "No mouse sensor or scroll controls for this device."));
        }
        ui.add_space(4.0);
        divider(ui);

        // Keyboard switches
        ui.label(h3("Keyboard response"));
        let is_keyboard_category = matches!(spec.category, DeviceCategory::Keyboard | DeviceCategory::Keypad);
        if !is_keyboard_category {
            ui.label(note(ui, "No keyboard response controls for this device."));
        } else {
            if caps.rapid_trigger || caps.analog || caps.remap {
                ui.label(RichText::new("Profile only: this build sends no game-mode, Hypershift, Rapid Trigger or Snap Tap command. Controls are disabled.").size(11.0).color(AMBER));
            }
            ui.add_enabled_ui(false, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut perf.game_mode, "Game mode (block Windows key shortcuts)").changed() {
                        changed = true;
                    }
                    if ui.checkbox(&mut perf.hypershift, "Hypershift (secondary bindings)").changed() {
                        changed = true;
                    }
                    if caps.rapid_trigger || caps.analog {
                        if ui.checkbox(&mut perf.rapid_trigger, "Rapid Trigger").changed() {
                            changed = true;
                        }
                    }
                    if caps.analog {
                        if ui.checkbox(&mut perf.snap_tap, "Snap Tap (socd clean-up)").changed() {
                            changed = true;
                        }
                    }
                });
                if caps.rapid_trigger || caps.analog {
                    ui.horizontal(|ui| {
                        ui.label(label("RAPID TRIGGER SENSITIVITY"));
                        if ui.add(egui::Slider::new(&mut perf.rapid_trigger_sensitivity, 0.1..=3.0).fixed_decimals(1)).changed() {
                            changed = true;
                        }
                    });
                }
            });
            if caps.analog {
                ui.horizontal(|ui| {
                    ui.label(label("ACTUATION POINT"));
                    if ui.add(egui::Slider::new(&mut perf.actuation_mm, 0.1..=4.0).suffix(" mm").fixed_decimals(1)).changed() {
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(label("RESET POINT"));
                    if ui.add(egui::Slider::new(&mut perf.reset_mm, 0.1..=perf.actuation_mm).suffix(" mm").fixed_decimals(1)).changed() {
                        changed = true;
                    }
                });
                ui.label(note(ui, "Analog switches: these two points are sent with every analog remap record (class 0x02, id 0x12) from the Controls tab."));
            }
        }
        ui.add_space(4.0);
        divider(ui);

        // Power
        ui.label(h3("Power and onboard memory"));
        let kb_mouse = driver::is_keyboard_or_mouse(spec);
        let facts = if kb_mouse { driver::device_facts(spec) } else { None };
        let idle_ok = if kb_mouse { facts.map(|f| f.idle_time).unwrap_or(false) } else { caps.wireless };
        let low_ok = if kb_mouse { facts.map(|f| f.low_battery).unwrap_or(false) } else { caps.battery };
        ui.label(RichText::new("Profile only: this build sends no onboard-profile-count, lighting-idle or wireless-power-saving command. Controls are disabled.").size(11.0).color(AMBER));
        ui.add_enabled_ui(false, |ui| {
            ui.columns(2, |cols| {
                cols[0].horizontal(|ui| {
                    ui.label(label("ONBOARD PROFILES"));
                    let power_reason = "Profile only: this build sends no onboard-profile-count, lighting-idle or wireless-power-saving command.";
                    if ui.add(egui::DragValue::new(&mut perf.onboard_profiles).range(1..=caps.onboard_profiles.max(1))).on_disabled_hover_text(power_reason).changed() {
                        changed = true;
                    }
                });
                cols[1].horizontal(|ui| {
                    ui.label(label("IDLE LIGHTING"));
                    if ui.add(egui::DragValue::new(&mut perf.idle_lighting_minutes).range(1..=60).suffix(" min")).on_disabled_hover_text("Profile only: this build sends no onboard-profile-count, lighting-idle or wireless-power-saving command.").changed() {
                        changed = true;
                    }
                });
            });
            if caps.wireless {
                if ui.checkbox(&mut perf.wireless_power_save, "Wireless power saving").on_disabled_hover_text("Profile only: this build sends no onboard-profile-count, lighting-idle or wireless-power-saving command.").changed() {
                    changed = true;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(label("SLEEP"));
            if idle_ok {
                if ui.add(egui::DragValue::new(&mut perf.sleep_minutes).range(1..=15).suffix(" min")).changed() {
                    changed = true;
                }
            } else {
                ui.add_enabled(false, egui::DragValue::new(&mut perf.sleep_minutes).range(1..=15).suffix(" min")).on_disabled_hover_text("No published sleep or idle-time command for this model.");
                ui.label(RichText::new("Not sent: no published sleep command for this model.").size(11.0).color(AMBER));
            }
        });
        if caps.wireless {
            ui.horizontal_wrapped(|ui| {
                ui.label(label("LOW BATTERY"));
                let low_sent = idle_ok && low_ok;
                if low_sent {
                    if ui.add(egui::Slider::new(&mut perf.low_battery_threshold, 5..=25).suffix("%")).changed() {
                        changed = true;
                    }
                } else {
                    ui.add_enabled(false, egui::Slider::new(&mut perf.low_battery_threshold, 5..=25).suffix("%")).on_disabled_hover_text("No published low-battery command for this model.");
                    ui.label(RichText::new("Not sent: no published low-battery command for this model.").size(11.0).color(AMBER));
                }
            });
            if idle_ok && low_ok {
                ui.label(note(ui, "Push sends idle timeout (class 0x07, id 0x03, 60-900 s) and the low-battery threshold (class 0x07, id 0x01, 5-25%)."));
            } else if idle_ok {
                ui.label(note(ui, "Push sends idle timeout (class 0x07, id 0x03, 60-900 s)."));
            }
        } else if caps.battery {
            ui.label(note(ui, "No sleep or battery-threshold command is sent for this model in this build."));
        }
        ui.add_space(6.0);
        banner(ui, CYAN, "Profile-first design.", "If a model rejects a command, the guard logs the reply and nothing else is guessed. Controls disabled above cannot be sent for this model; nothing is sent for them.");
    });

    if read_dpi || read_stages || read_polling {
        if read_dpi {
            match app.read_dpi_key(key) {
                Ok((x, y)) => {
                    let dpi = x.max(y).clamp(100, 50_000) as u32;
                    let idx = settings
                        .performance
                        .active_dpi_stage
                        .min(settings.performance.dpi_stages.len().saturating_sub(1));
                    if let Some(stage) = settings.performance.dpi_stages.get_mut(idx) {
                        *stage = dpi;
                    }
                    let slot = app.data.settings_for_device(key, spec);
                    slot.performance.dpi_stages = settings.performance.dpi_stages.clone();
                    app.dirty();
                    app.ok(format!("Read from {}: {dpi} DPI (X {x}, Y {y}).", spec.name));
                }
                Err(err) => app.err(err),
            }
        }
        if read_stages {
            match app.read_dpi_stages_key(key) {
                Ok((stages, active)) if !stages.is_empty() => {
                    settings.performance.dpi_stages = stages.iter().take(5).map(|d| (*d).clamp(100, 50_000)).collect();
                    settings.performance.active_dpi_stage = active.min(settings.performance.dpi_stages.len().saturating_sub(1));
                    let slot = app.data.settings_for_device(key, spec);
                    slot.performance = settings.performance.clone();
                    app.dirty();
                    app.ok(format!(
                        "Read from {}: {} DPI stage(s), active stage {}.",
                        spec.name,
                        settings.performance.dpi_stages.len(),
                        settings.performance.active_dpi_stage + 1
                    ));
                }
                Ok(_) => app.err("The device replied with an empty DPI stage list."),
                Err(err) => app.err(err),
            }
        }
        if read_polling {
            match app.read_polling_rate_key(key) {
                Ok(hz) => {
                    settings.performance.polling_rate = hz;
                    let slot = app.data.settings_for_device(key, spec);
                    slot.performance.polling_rate = hz;
                    app.dirty();
                    app.ok(format!("Read from {}: polling rate {hz} Hz.", spec.name));
                }
                Err(err) => app.err(err),
            }
        }
    }

    if reset {
        let keep_onboard = settings.performance.onboard_profiles;
        settings.performance = PerformanceSettings::default();
        settings.performance.onboard_profiles = keep_onboard;
        changed = true;
    }
    if changed {
        settings.performance.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.performance = settings.performance.clone();
        app.dirty();
    }
    if push {
        app.push_performance_key(key);
    }
}

fn action_display(action: &MappingAction, macros: &[crate::core::macro_engine::MacroDef]) -> String {
    match action {
        MappingAction::Macro(name) => {
            let resolved = macros.iter().find(|m| m.name == *name || m.id == *name).map(|m| m.name.clone()).unwrap_or_else(|| name.clone());
            format!("Macro: {resolved}")
        }
        other => other.label(),
    }
}

fn controls_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    if crate::driver::k64_pid_supported(spec.pid) {
        tab_card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(h2("Controls and remapping"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, "NOT SUPPORTED ON KRAKEN V4", AMBER);
                });
            });
            banner(ui, AMBER, "No button remap command for Kraken V4.", "The Kraken V4 64-byte HID protocol in this build has no published button or button-remap command, so no button map or Send remap button is shown. Macros still play through Windows keyboard and mouse input from the Macros page.");
        });
        return;
    }
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let macros = app.data.macros.clone();
    let profile_slot = (app.data.profile_index(&app.data.active_profile_id).unwrap_or(0) + 1).min(5) as u8;
    let mut changed = false;
    let mut send_binding: Option<ControlBinding> = None;

    tab_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(h2("Controls and remapping"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge(ui, &format!("PROFILE SLOT {profile_slot}"), CYAN);
                badge(ui, if spec.capabilities.remap { "REMAP SUPPORTED" } else { "PROFILE-ONLY" }, if spec.capabilities.remap { ACCENT } else { AMBER });
                badge(ui, "UNTESTED ON HARDWARE", AMBER);
            });
        });
        ui.label(body("Changes save to this profile immediately. Send remap builds a class 0x02 record: mouse buttons use id 0x0C, keyboard keys use id 0x0D, and analog keyboards use id 0x12 with actuation and reset points. Remap records have not been tested on a keyboard or mouse on this PC yet."));
        ui.add_space(4.0);
        banner(ui, AMBER, "Compatibility note.", "Only controls with a published hardware slot can be sent. Handset, controller and media controls stay profile-only. Key IDs follow the public Razer key-numbering layout, so verify unusual keys on your exact model.");
        ui.add_space(8.0);

        if settings.controls.is_empty() {
            empty_state(ui, "No controls", "This device has no control map in the profile.");
        }

        for (i, binding) in settings.controls.iter_mut().enumerate() {
            let before_action = binding.action.clone();
            let before_hyp = binding.hypershift;
            Frame::new()
                .fill(Color32::from_rgb(12, 18, 28))
                .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(120.0);
                            ui.label(RichText::new(&binding.label).size(12.5).strong().color(TEXT));
                            ui.label(RichText::new(if binding.hardware_code == 0 { "profile only".to_string() } else { format!("slot 0x{:02X}", binding.hardware_code) }).size(10.5).color(if binding.hardware_code == 0 { MUTED } else { CYAN }).monospace());
                        });
                        let lock_reason = "Locked to its factory action; this control cannot be remapped.";
                        let editable = !binding.locked;
                        ui.add_enabled_ui(editable, |ui| {
                            if spec.capabilities.hypershift {
                                let mut hyp = binding.hypershift;
                                if ui.add(egui::Button::new(RichText::new(if hyp { "HYPERSHIFT" } else { "BASE LAYER" }).size(10.5).strong().color(if hyp { PURPLE } else { MUTED })).fill(if hyp { Color32::from_rgb(34, 24, 58) } else { SURFACE_2 }).stroke(Stroke::new(1.0_f32, if hyp { PURPLE } else { BORDER })).corner_radius(6)).on_hover_text("Toggle between base layer and Hypershift layer").on_disabled_hover_text(lock_reason).clicked() {
                                    binding.hypershift = !hyp;
                                    hyp = binding.hypershift;
                                    let _ = hyp;
                                }
                            }
                            let current_label = action_display(&binding.action, &macros);
                            ComboBox::from_id_salt(("ctrl_action", i)).selected_text(current_label).width(210.0).show_ui(ui, |ui| {
                                for choice in MappingAction::all_choices() {
                                    if matches!(choice, MappingAction::Keystroke(_)) {
                                        continue;
                                    }
                                    ui.selectable_value(&mut binding.action, choice.clone(), choice.label());
                                }
                                let ks = match &binding.action {
                                    MappingAction::Keystroke(s) => s.clone(),
                                    _ => "Ctrl+C".into(),
                                };
                                ui.selectable_value(&mut binding.action, MappingAction::Keystroke(ks), "Keystrokeâ€¦");
                                for m in &macros {
                                    ui.selectable_value(&mut binding.action, MappingAction::Macro(m.name.clone()), format!("Macro: {}", m.name));
                                }
                            }).response.on_disabled_hover_text(lock_reason);
                            if let MappingAction::Keystroke(chord) = &mut binding.action {
                                let _ = ui.add(egui::TextEdit::singleline(chord).hint_text("Ctrl+Shift+Q").desired_width(110.0)).on_disabled_hover_text(lock_reason);
                            }
                        });
                        if let MappingAction::Macro(name) = &binding.action {
                            let found = macros.iter().any(|m| m.name == *name || m.id == *name);
                            if !found {
                                badge(ui, "MACRO MISSING", AMBER);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let remap_reason: Option<&str> = if binding.locked {
                                Some(lock_reason)
                            } else if binding.hardware_code == 0 {
                                Some("No published wire remap slot for this control; saved in the profile only.")
                            } else if matches!(binding.action, MappingAction::Default) {
                                Some("Default action keeps the factory binding; there is nothing to send.")
                            } else {
                                None
                            };
                            if let Some(reason) = remap_reason {
                                ui.add_enabled(false, egui::Button::new(RichText::new("Send remap").size(12.0)).corner_radius(7)).on_disabled_hover_text(reason);
                            } else if secondary_button(ui, "Send remap").clicked() {
                                send_binding = Some(binding.clone());
                            }
                        });
                    });
                    if binding.locked && binding.hardware_code != 0 {
                        ui.label(note(ui, &format!("{} stays locked to its factory action.", binding.label)));
                    } else if matches!(binding.action, MappingAction::Default) && binding.hardware_code != 0 {
                        ui.label(note(ui, "Default action keeps the factory binding; Send remap is disabled for it."));
                    }
                });
            ui.add_space(4.0);
            if binding.action != before_action || binding.hypershift != before_hyp {
                changed = true;
            }
        }
        let _ = send_binding.as_ref();
        ui.add_space(4.0);
        ui.label(note(ui, "Macro bindings use the macro slot (index + 1) in the class 0x02 record. Keystroke chords accept Ctrl, Alt, Shift and Win with a key name, for example Ctrl+C."));
    });

    if changed {
        let slot = app.data.settings_for_device(key, spec);
        slot.controls = settings.controls.clone();
        app.dirty();
    }
    if let Some(mut binding) = send_binding {
        // Use the committed control plus current macro slot and analog points.
        if let Some(latest) = app
            .data
            .settings_for_device(key, spec)
            .controls
            .iter()
            .find(|c| c.id == binding.id)
            .cloned()
        {
            binding = latest;
        }
        let macro_slot = match &binding.action {
            MappingAction::Macro(name) => app
                .data
                .macros
                .iter()
                .position(|m| m.name == *name || m.id == *name)
                .map(|i| i as u16 + 1),
            _ => None,
        };
        let iface = app.interface_for(key);
        let analog = spec.capabilities.analog;
        match app.engine.apply_mapping(spec, &binding, profile_slot, analog, &settings, macro_slot, iface.as_ref(), &app.data) {
            Ok(msg) => app.ok(format!("{}: {msg}", spec.name)),
            Err(err) => {
                app.engine.log(LogLevel::Warn, format!("Remap '{}': {err}", binding.label));
                app.err(err);
            }
        }
    }
}

fn audio_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    if crate::driver::k64_pid_supported(spec.pid) {
        sound_view(app, ui, key, spec);
    } else {
        audio_tab_generic(app, ui, key, spec);
    }
}

fn kraken_endpoint_banners(app: &SynapsisApp, ui: &mut egui::Ui, endpoint_block: &Option<String>) {
    if let Some(reason) = endpoint_block {
        ui.add_space(4.0);
        if app.data.settings.audio_guard {
            banner(
                ui,
                AMBER,
                "Audio Guard is ON.",
                "Apply to headset, Read from headset and Read Windows levels are stopped: no HID audio commands are sent and Windows audio endpoints are not opened. Turn Audio Guard off in Settings to apply or read.",
            );
        } else {
            banner(ui, AMBER, "Windows endpoints paused.", reason);
        }
    }
}

fn audio_status_box(app: &SynapsisApp, ui: &mut egui::Ui, key: &str) {
    if let Some((status_key, ok, msg)) = app.audio_status.clone() {
        if status_key == key {
            ui.add_space(8.0);
            let (color, title) = if ok {
                (ACCENT, "LAST AUDIO ACTION")
            } else if msg.contains("no linked headset") {
                (RED, "NO HEADSET LINKED TO DONGLE")
            } else if msg.to_ascii_lowercase().contains("did not answer") {
                (RED, "HEADSET DID NOT ANSWER")
            } else {
                (RED, "AUDIO ACTION STOPPED")
            };
            Frame::new()
                .fill(Color32::from_rgb(10, 16, 26))
                .stroke(Stroke::new(1.0_f32, color))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title).size(10.5).strong().color(color));
                    ui.label(body(msg));
                });
        }
    }
}

fn sound_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_levels = false;
    let mut read_hid = false;
    let caps = &spec.capabilities;
    let endpoint_block = app.engine.audio_endpoint_block(&app.data);
    let endpoint_map = crate::driver::audio_endpoints::endpoint_pid_supported(spec.pid);
    let thx_ok = app
        .device(key)
        .and_then(|d| d.probe.clone())
        .map(|p| p.thx_container.is_some())
        .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let audio_guard_on = app.data.settings.audio_guard;
    let endpoints_paused = endpoint_block.is_some();
    let a = &mut settings.audio;
    let is_wireless = caps.wireless;
    let mut spatial = a.spatial_audio;

    // Hero band: drawn headset glyph on a dotted panel + STEREO / THX SPATIAL AUDIO switch.
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(380.0, 140.0), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(13, 13, 13));
            let mut yy = rect.top() + 12.0;
            while yy < rect.bottom() - 4.0 {
                let mut xx = rect.left() + 12.0;
                while xx < rect.right() - 4.0 {
                    p.circle_filled(egui::pos2(xx, yy), 1.1, Color32::from_rgb(36, 36, 36));
                    xx += 16.0;
                }
                yy += 16.0;
            }
            let c = rect.center();
            p.circle_stroke(egui::pos2(c.x, c.y - 4.0), 36.0, Stroke::new(6.0_f32, Color32::from_rgb(70, 70, 70)));
            p.circle_stroke(egui::pos2(c.x, c.y - 4.0), 36.0, Stroke::new(2.0_f32, ACCENT));
            for dx in [-40.0_f32, 40.0] {
                let cup = egui::Rect::from_center_size(egui::pos2(c.x + dx, c.y + 14.0), egui::vec2(18.0, 36.0));
                p.rect_filled(cup, CornerRadius::same(7), Color32::from_rgb(45, 45, 45));
                p.rect_stroke(cup, CornerRadius::same(7), Stroke::new(1.5_f32, ACCENT), egui::StrokeKind::Inside);
            }
            p.circle_filled(egui::pos2(c.x + 36.0, c.y + 18.0), 4.0, ACCENT);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                card_heading(ui, "AUDIO EQ");
                ui.label(RichText::new("Switch Audio EQ").size(18.0).strong().color(TEXT));
                ui.add_space(2.0);
                if is_wireless {
                    badge(ui, "WIRELESS DONGLE 0x056C", AMBER);
                }
                let badge_text = match (endpoint_map, thx_ok) {
                    (true, true) => "LIVE HID + THX V3 + ENDPOINTS",
                    (true, false) => "LIVE HID + WINDOWS ENDPOINTS",
                    (false, true) => "LIVE HID + THX V3",
                    (false, false) => "LIVE HID AUDIO",
                };
                ui.horizontal(|ui| {
                    badge(ui, badge_text, ACCENT);
                });
                ui.add_space(4.0);
                if thx_ok {
                    if choice_chips(ui, &mut spatial, &[(false, "STEREO"), (true, "THX SPATIAL AUDIO")]) {
                        a.spatial_audio = spatial;
                        changed = true;
                    }
                    ui.label(note(ui, "THX Spatial Audio uses the THX V3 native API with HID 0x9E/0x1E firmware speaker EQ status sync."));
                } else {
                    badge(ui, "STEREO", ACCENT);
                    ui.label(note(ui, "THX Spatial Audio is not available for this device. Stereo only."));
                }
            });
        });
    });
    ui.add_space(10.0);
    kraken_endpoint_banners(app, ui, &endpoint_block);
    ui.add_space(4.0);

    let total = ui.available_width();
    let left_w = (total * 0.58).max(420.0).min(total - 320.0);
    let right_w = (total - left_w - 12.0).max(300.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "AUDIO EQUALIZER", "Adjust the sound with the 10-band equalizer. Preset chips select the headset preset; moving a band switches to Custom.");
                ui.label(note(ui, "Choose a preset or tune the bands. The graph shows the bands last read from the headset or edited here."));
                ui.add_space(4.0);
                let mut preset = a.eq_preset;
                if choice_chips(ui, &mut preset, &[
                    (EqPreset::Game, "GAME"),
                    (EqPreset::Movie, "MOVIE"),
                    (EqPreset::Music, "MUSIC"),
                    (EqPreset::Custom, "CUSTOM"),
                ]) {
                    a.eq_preset = preset;
                    changed = true;
                }
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 150.0), Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(12, 12, 12));
                painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, BORDER_SOFT), egui::StrokeKind::Inside);
                painter.line_segment([egui::pos2(rect.left() + 10.0, rect.center().y), egui::pos2(rect.right() - 10.0, rect.center().y)], Stroke::new(1.0_f32, Color32::from_rgb(50, 50, 50)));
                let band_count = a.eq_bands.len().max(1);
                let bw = (rect.width() - 24.0) / band_count as f32;
                for (i, val) in a.eq_bands.iter().enumerate() {
                    let h = (val.abs() / 12.0) * (rect.height() * 0.40);
                    let cx = rect.left() + 12.0 + bw * (i as f32 + 0.5);
                    let bar = if *val >= 0.0 {
                        egui::Rect::from_center_size(egui::pos2(cx, rect.center().y - h / 2.0), egui::vec2((bw * 0.46).max(4.0), h.max(1.5)))
                    } else {
                        egui::Rect::from_center_size(egui::pos2(cx, rect.center().y + h / 2.0), egui::vec2((bw * 0.46).max(4.0), h.max(1.5)))
                    };
                    painter.rect_filled(bar, CornerRadius::same(2), ACCENT);
                    painter.text(egui::pos2(cx, rect.bottom() - 4.0), egui::Align2::CENTER_BOTTOM, EQ_FREQUENCIES[i], egui::FontId::monospace(8.5), MUTED);
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, val) in a.eq_bands.iter_mut().enumerate() {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(EQ_FREQUENCIES[i]).size(9.0).color(MUTED).monospace());
                            let mut v = *val as f64;
                            if ui.add(egui::Slider::new(&mut v, -12.0..=12.0).vertical().show_value(false).custom_formatter(|v, _| format!("{:+.1} dB", v))).changed() {
                                *val = v as f32;
                                a.eq_preset = EqPreset::Custom;
                                changed = true;
                            }
                        });
                    }
                });
                ui.label(note(ui, "10-band EQ from 31 Hz to 16 kHz, -12 dB to +12 dB. The graph shows the bands last read from the headset (0x15) or edited here; the preset chips select only the 0x13/0x93 preset and do not replace these bands. Moving any band switches the preset to Custom. Apply sends 0x93 Custom first, then the curve (0x95). Read from headset reads preset 0x13 and bands 0x15 from the device."));
            });
        });
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(right_w);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                card_heading_row(ui, "VOLUME", "Playback volume and mute for the Kraken V4 Game endpoint in Windows.");
                if endpoint_map {
                    let mut vol = a.master_volume as f32;
                    if razer_slider(ui, &mut vol, 0.0, 100.0, ui.available_width(), "0", "100", 0) {
                        a.master_volume = vol.round().clamp(0.0, 100.0) as u8;
                        changed = true;
                    }
                    ui.add_space(4.0);
                    if razer_toggle(ui, &mut a.master_muted, "Mute playback") {
                        changed = true;
                    }
                    ui.label(note(ui, "Uses the Kraken V4 Game playback endpoint in Windows. Read Windows levels fills these from Windows."));
                } else {
                    ui.label(note(ui, "Playback volume and mute are not mapped for this model in this build. No controls are shown."));
                }
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                card_heading_row(ui, "GAME/CHAT BALANCE", "Move between game audio and chat audio. 0 = full chat, 10 = middle, 20 = full game.");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MORE CHAT").size(9.5).strong().color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("MORE GAME").size(9.5).strong().color(MUTED));
                    });
                });
                let mut bal = a.game_chat_hw as i32;
                if razer_slider_i32(ui, &mut bal, 0, 20, ui.available_width(), "0", "20") {
                    a.game_chat_hw = bal.clamp(0, 20) as u8;
                    changed = true;
                }
                ui.label(RichText::new(format!("{} / 20", a.game_chat_hw)).size(11.5).color(TEXT_DIM).monospace());
                ui.label(note(ui, "0 = full chat, 10 = middle, 20 = full game. Read from headset uses GET 0xE5; Apply sends SET 0xE4 and reads the value back."));
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button_with(ui, "Apply to headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to apply.").clicked() {
                        apply = true;
                    }
                    if secondary_button_with(ui, "Read from headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to read headset audio values.").clicked() {
                        read_hid = true;
                    }
                    if endpoint_map {
                        let read_reason = if audio_guard_on {
                            "Audio Guard is ON in Settings. Turn it off to read Windows levels."
                        } else {
                            "Windows endpoints are paused while a game, linked game or fullscreen app is detected."
                        };
                        if secondary_button_with(ui, "Read Windows levels", !endpoints_paused, read_reason).clicked() {
                            read_levels = true;
                        }
                    }
                });
                let action_note = if thx_ok {
                    "Read from headset sends HID GET queries and reads THX V3 API state; it writes nothing. Apply sends the HID settings, THX V3 controls and Windows levels, and checks each written value with a read-back."
                } else {
                    "Read from headset sends HID GET queries; it writes nothing. Apply sends the HID settings and Windows levels, and checks each written value with a read-back."
                };
                ui.label(note(ui, action_note));
                audio_status_box(app, ui, key);
            });
        });
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if apply {
        app.push_audio_key(key);
    }
    if read_levels {
        app.read_audio_endpoints_key(key);
    }
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn enhancement_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_hid = false;
    let thx_ok = app
        .device(key)
        .and_then(|d| d.probe.clone())
        .map(|p| p.thx_container.is_some())
        .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let audio_guard_on = app.data.settings.audio_guard;
    let a = &mut settings.audio;

    if !thx_ok {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "AUDIO ENHANCEMENT", "THX V3 audio enhancements need the THX container.");
            ui.label(note(ui, "THX V3 audio enhancements are not available for this device in this build. No controls are shown."));
        });
        return;
    }

    let sel_id = egui::Id::new(("kraken_enh", key));
    let mut sel: u8 = ui.memory_mut(|m| m.data.get_temp::<u8>(sel_id)).unwrap_or(1);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "AUDIO ENHANCEMENT", "THX V3 render enhancements: Bass Boost, Sound Normalization and Voice Clarity.");
        ui.horizontal(|ui| {
            if razer_toggle(ui, &mut a.spatial_audio, "THX Spatial Audio") {
                changed = true;
            }
            let fw_eq = if a.spatial_audio { "off" } else { "on" };
            ui.label(note(ui, &format!("Firmware speaker EQ status sent with Apply: {fw_eq} (HID 0x9E, GET 0x1E read-back).")));
        });
        ui.add_space(8.0);
        if choice_chips(ui, &mut sel, &[
            (0u8, "SOUND NORMALIZATION"),
            (1u8, "BASS BOOST"),
            (2u8, "VOICE CLARITY"),
        ]) {
            ui.memory_mut(|m| m.data.insert_temp(sel_id, sel));
        }
        ui.add_space(6.0);
        match sel {
            0 => {
                if razer_toggle(ui, &mut a.sound_normalization, "Sound Normalization") {
                    changed = true;
                }
                let mut v = a.sound_normalization_level as f32;
                if razer_slider(ui, &mut v, 0.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                    a.sound_normalization_level = v.round().clamp(0.0, 100.0) as u8;
                    changed = true;
                }
            }
            1 => {
                if razer_toggle(ui, &mut a.bass_boost, "Bass Boost") {
                    changed = true;
                }
                let mut v = a.bass_boost_level as f32;
                if razer_slider(ui, &mut v, 0.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                    a.bass_boost_level = v.round().clamp(0.0, 100.0) as u8;
                    changed = true;
                }
            }
            _ => {
                if razer_toggle(ui, &mut a.voice_clarity, "Voice Clarity") {
                    changed = true;
                }
                let mut v = a.voice_clarity_level as f32;
                if razer_slider(ui, &mut v, 0.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                    a.voice_clarity_level = v.round().clamp(0.0, 100.0) as u8;
                    changed = true;
                }
            }
        }
        ui.label(note(ui, "THX V3 render API: Get/SetRenderBassBoost, Get/SetRenderNormalization and Get/SetRenderVocalClarity with their level getters/setters (0..100, Synapse scale). Read from headset fills these; Apply writes each value and checks the getter read-back."));
        ui.label(note(ui, "Microphone voice clarity, high-pass filter, mic preview, noise cancellation, sensitivity and volume normalization are on the MIC tab and use the THX V3 capture API."));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button_with(ui, "Apply to headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to apply.").clicked() {
                apply = true;
            }
            if secondary_button_with(ui, "Read from headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to read headset audio values.").clicked() {
                read_hid = true;
            }
        });
        ui.label(note(ui, "Read from headset sends HID GET queries and reads THX V3 API state; it writes nothing. Apply sends the HID settings and THX V3 controls, and checks each written value with a read-back."));
        audio_status_box(app, ui, key);
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if apply {
        app.push_audio_key(key);
    }
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn power_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_hid = false;
    let audio_guard_on = app.data.settings.audio_guard;
    let a = &mut settings.audio;

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "WIRELESS POWER SAVING", "Device will turn off after (mins) of inactivity when running on battery.");
        let mut on = a.wireless_timeout_min != 0;
        if razer_toggle(ui, &mut on, "Turn off after inactivity") {
            a.wireless_timeout_min = if on { 15 } else { 0 };
            changed = true;
        }
        ui.label(RichText::new("Device will turn off after (mins) of inactivity when running on battery.").size(12.5).color(TEXT_DIM));
        ui.add_space(6.0);
        if a.wireless_timeout_min != 0 {
            let mut t = a.wireless_timeout_min as i32;
            if razer_slider_i32(ui, &mut t, 15, 60, 360.0, "15", "60") {
                a.wireless_timeout_min = t.clamp(15, 60) as u8;
                changed = true;
            }
        }
        ui.label(note(ui, "0 = off, or 15 to 60 minutes. GET 0xAC reads the timeout and SET 0xAC writes it. The app uses this command on the wireless dongle path only."));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button_with(ui, "Apply to headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to apply.").clicked() {
                apply = true;
            }
            if secondary_button_with(ui, "Read from headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to read headset audio values.").clicked() {
                read_hid = true;
            }
        });
        ui.label(note(ui, "Read from headset sends HID GET queries; it writes nothing. Apply sends the HID settings and checks each written value with a read-back."));
        audio_status_box(app, ui, key);
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if apply {
        app.push_audio_key(key);
    }
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn demo_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let thx_ok = app
        .device(key)
        .and_then(|d| d.probe.clone())
        .map(|p| p.thx_container.is_some())
        .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let mut spatial = settings.audio.spatial_audio;
    let mut changed = false;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            if thx_ok {
                if choice_chips(ui, &mut spatial, &[(false, "STEREO"), (true, "THX SPATIAL AUDIO")]) {
                    changed = true;
                }
            } else {
                badge(ui, "STEREO", ACCENT);
            }
            ui.label(RichText::new("Experience the difference.").size(22.0).strong().color(TEXT));
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(820.0), 260.0), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(12, 12, 12));
            p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, BORDER_SOFT), egui::StrokeKind::Inside);
            let c = rect.center();
            p.circle_filled(c, 44.0, Color32::from_rgb(28, 28, 28));
            p.circle_stroke(c, 44.0, Stroke::new(2.0_f32, ACCENT));
            let tri = vec![egui::pos2(c.x - 9.0, c.y - 14.0), egui::pos2(c.x - 9.0, c.y + 14.0), egui::pos2(c.x + 15.0, c.y)];
            p.add(egui::Shape::convex_polygon(tri, ACCENT, Stroke::NONE));
            p.text(egui::pos2(c.x, rect.bottom() - 22.0), egui::Align2::CENTER_CENTER, "THX SPATIAL AUDIO DEMO", egui::FontId::proportional(11.0), MUTED);
            ui.label(note(ui, "Audio demo playback is not included in this build. The switch above changes the headset THX Spatial Audio setting; press Apply on the SOUND tab to send it."));
        });
    });
    if changed {
        settings.audio.spatial_audio = spatial;
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
}
fn mic_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    if !crate::driver::k64_pid_supported(spec.pid) {
        return;
    }
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_levels = false;
    let mut read_hid = false;
    let caps = &spec.capabilities;
    let endpoint_block = app.engine.audio_endpoint_block(&app.data);
    let endpoint_map = crate::driver::audio_endpoints::endpoint_pid_supported(spec.pid);
    let thx_ok = app
        .device(key)
        .and_then(|d| d.probe.clone())
        .map(|p| p.thx_container.is_some())
        .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let audio_guard_on = app.data.settings.audio_guard;
    let endpoints_paused = endpoint_block.is_some();
    let is_wireless = caps.wireless;
    let a = &mut settings.audio;

    tab_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            card_heading(ui, "MICROPHONE");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_wireless {
                    badge(ui, "HEADSET VIA DONGLE 0x056C", AMBER);
                }
                let badge_text = match (endpoint_map, thx_ok) {
                    (true, true) => "LIVE HID + THX V3 + ENDPOINTS",
                    (true, false) => "LIVE HID + WINDOWS ENDPOINTS",
                    (false, true) => "LIVE HID + THX V3",
                    (false, false) => "LIVE HID AUDIO",
                };
                badge(ui, badge_text, ACCENT);
            });
        });
        let mic_banner = if thx_ok {
            "Headset mic mute, mic EQ preset, sidetone enable and sidetone level use 64-byte HID commands with a GET read-back. Mic voice clarity, high-pass filter, mic preview, noise cancellation, mic sensitivity and mic volume normalization use the THX V3 capture API (SetCaptureDevice plus capture getters/setters) and are read back. Mic volume and Windows capture mute use the Kraken V4 Chat microphone endpoint in Windows. Read from headset fills the controls from the device replies and THX getters."
        } else {
            "Headset mic mute, mic EQ preset, sidetone enable and sidetone level use 64-byte HID commands with a GET read-back. Mic volume and Windows capture mute use the Kraken V4 Chat microphone endpoint in Windows. Read from headset fills the controls from the device replies."
        };
        banner(ui, CYAN, "Kraken V4 microphone settings.", mic_banner);
        kraken_endpoint_banners(app, ui, &endpoint_block);
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                ui.label(h3("Mic input"));
                if endpoint_map {
                    ui.horizontal(|ui| {
                        ui.label(label("MIC VOLUME"));
                        if ui.add(egui::Slider::new(&mut a.mic_volume, 0..=100).suffix("%")).changed() {
                            changed = true;
                        }
                    });
                    if ui.checkbox(&mut a.mic_muted, "Mute microphone in Windows").changed() {
                        changed = true;
                    }
                    ui.label(note(ui, "Uses the Kraken V4 Chat microphone endpoint in Windows. Read Windows levels fills these from Windows."));
                } else {
                    ui.label(note(ui, "Microphone volume and mute are not mapped for this model in this build. No controls are shown."));
                }
                ui.add_space(6.0);
                if ui.checkbox(&mut a.mic_muted_hw, "Mute microphone on the headset (HID)").changed() {
                    changed = true;
                }
                ui.label(note(ui, "Reads with GET 0x55 and writes with SET 0xE9. Apply reads the state back. This is the headset mute state, separate from the Windows capture endpoint mute."));
            });

            cols[1].vertical(|ui| {
                ui.label(h3("Mic tone and monitoring"));
                ui.label(label("MIC EQ PRESET"));
                let mut meq = a.mic_eq_mode;
                if choice_chips(ui, &mut meq, &MicEqMode::all().map(|m| (m, m.label()))) {
                    a.mic_eq_mode = meq;
                    changed = true;
                }
                ui.label(note(ui, "Mic boost, Broadcast and Conference are the three Kraken V4 microphone presets. Read with GET 0x16, write with SET 0x96."));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut a.mic_sidetone, "Sidetone (mic monitoring)").changed() {
                        changed = true;
                    }
                    let steps = ((a.mic_sidetone_level.min(100) as u16 * 15 + 50) / 100) as u8;
                    ui.label(RichText::new(format!("{steps}/15 hardware steps")).size(11.0).color(MUTED));
                });
                ui.horizontal(|ui| {
                    ui.label(label("SIDETONE LEVEL"));
                    if ui.add(egui::Slider::new(&mut a.mic_sidetone_level, 0..=100).suffix("%")).changed() {
                        changed = true;
                    }
                });
                ui.label(note(ui, "Sends the 16-step sidetone level (0x99) and the on/off flag (0x98). Read with GET 0x18 and 0x19."));
                if thx_ok {
                    ui.add_space(8.0);
                    divider(ui);
                    ui.label(h3("Mic enhancement (THX V3 capture API)"));
                    if ui.checkbox(&mut a.mic_voice_clarity, "Mic voice clarity").changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(label("MIC VOICE CLARITY"));
                        if ui.add(egui::Slider::new(&mut a.mic_voice_clarity_level, 0..=100).suffix("%")).changed() {
                            changed = true;
                        }
                    });
                    ui.label(note(ui, "SetCaptureVocalClarity + SetCaptureVocalClarityLevel (0..100); GetCaptureVocalClarity and GetCaptureVocalClarityLevel are read back after apply."));
                    ui.add_space(4.0);
                    if ui.checkbox(&mut a.mic_highpass_filter, "Mic high-pass filter").changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(label("HIGH-PASS CUTOFF"));
                        if ui.add(egui::Slider::new(&mut a.mic_highpass_hz, 20..=400).suffix(" Hz")).changed() {
                            changed = true;
                        }
                    });
                    if ui.checkbox(&mut a.mic_preview, "Mic preview").changed() {
                        changed = true;
                    }
                    ui.label(note(ui, "THX V3 capture API: Get/SetCaptureHighpass with Get/SetCaptureHighpassLevel (Hz) and Get/SetCapturePreview. Apply writes each value and checks the getter read-back."));
                    ui.add_space(4.0);
                    if ui.checkbox(&mut a.mic_ambient_noise_reduction, "Mic noise cancellation").changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(label("NOISE CANCELLATION"));
                        if ui.add(egui::Slider::new(&mut a.mic_anr_level, 10..=100).suffix("%")).changed() {
                            changed = true;
                        }
                    });
                    ui.label(note(ui, "SetCaptureNoiseReduction + SetCaptureNoiseReductionLevel. UI 10..100 maps to THX 10..60 (Synapse scaling); GetCaptureNoiseReduction and GetCaptureNoiseReductionLevel are read back after apply."));
                    ui.add_space(4.0);
                    if ui.checkbox(&mut a.mic_sensitivity_enabled, "Mic sensitivity (THX voice gate)").changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(label("SENSITIVITY"));
                        if ui.add(egui::Slider::new(&mut a.mic_sensitivity, 1..=5)).changed() {
                            changed = true;
                        }
                        ui.label(RichText::new(format!("{} / 5 Â· {:.0} dB", a.mic_sensitivity, crate::driver::thx::sensitivity_to_db(a.mic_sensitivity))).size(11.5).color(TEXT_DIM).monospace());
                    });
                    ui.label(note(ui, "SetCaptureVoiceGate + SetCaptureVoiceGateLevel. Steps 1..5 map to -60, -50, -40, -30 and -20 dB (10*n - 70); GetCaptureVoiceGate and GetCaptureVoiceGateLevel are read back after apply."));
                    ui.add_space(4.0);
                    if ui.checkbox(&mut a.mic_volume_normalization, "Mic volume normalization").changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(label("NORMALIZATION"));
                        if ui.add(egui::Slider::new(&mut a.mic_volume_normalization_level, 10..=100).suffix("%")).changed() {
                            changed = true;
                        }
                    });
                    ui.label(note(ui, "SetCaptureNormalization + SetCaptureNormalizationLevel (10..100); GetCaptureNormalization and GetCaptureNormalizationLevel are read back after apply."));
                }
            });
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button_with(ui, "Apply to headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to apply.").clicked() {
                apply = true;
            }
            if secondary_button_with(ui, "Read from headset", !audio_guard_on, "Audio Guard is ON in Settings. Turn it off to read headset audio values.").clicked() {
                read_hid = true;
            }
            if endpoint_map {
                let read_reason = if audio_guard_on {
                    "Audio Guard is ON in Settings. Turn it off to read Windows levels."
                } else {
                    "Windows endpoints are paused while a game, linked game or fullscreen app is detected."
                };
                if secondary_button_with(ui, "Read Windows levels", !endpoints_paused, read_reason).clicked() {
                    read_levels = true;
                }
            }
        });
        let action_note = if thx_ok {
            "Read from headset sends HID GET queries and reads THX V3 API state; it writes nothing. Apply sends the HID settings, THX V3 controls and Windows levels, and checks each written value with a read-back."
        } else {
            "Read from headset sends HID GET queries; it writes nothing. Apply sends the HID settings and Windows levels, and checks each written value with a read-back."
        };
        ui.label(note(ui, action_note));
        audio_status_box(app, ui, key);
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if apply {
        app.push_audio_key(key);
    }
    if read_levels {
        app.read_audio_endpoints_key(key);
    }
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn audio_tab_generic(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let _ = (app, key);
    tab_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(h2("Audio"));
        ui.add_space(4.0);
        banner(
            ui,
            AMBER,
            "No audio control for this model in this build.",
            "Synapsis has no confirmed audio command for this model and does not read or write Windows audio endpoints for it. No audio settings, previews or simulated outputs are shown.",
        );
        ui.add_space(6.0);
        ui.label(note(ui, &format!("{}: audio settings are not simulated here; the page stays empty until a confirmed command exists for this model.", spec.name)));
    });
}

fn info_tab(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec, dev: &mut RuntimeDevice, query: &mut bool, battery_read: &mut bool) {
    tab_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            card_heading(ui, "INFO");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if spec.capabilities.battery && secondary_button(ui, "Read battery").clicked() {
                    *battery_read = true;
                }
                if secondary_button(ui, "Query info").clicked() {
                    *query = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                ui.label(h3("Identity"));
                ui.label(label("DEVICE NAME (SAVED IN THIS PROFILE)"));
                let mut custom_name = app.data.settings_for_device_ref(key, spec).display_name.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut custom_name).hint_text(&spec.name).desired_width(260.0))
                    .changed()
                {
                    app.data.settings_for_device(key, spec).display_name = custom_name.clone();
                    app.dirty();
                }
                ui.label(note(ui, "Leave empty to use the catalog name. The name is saved with the device settings in the active profile and travels with profile export."));
                ui.add_space(4.0);
                kv_row(ui, "Catalog name", &spec.name);
                kv_row(ui, "Product ID", &format!("0x{:04X}", spec.pid));
                kv_row(ui, "Category", spec.category.label());
                kv_row(ui, "LED layout", &format!("{} Â· {} zones", spec.layout.label(), spec.mesh_zones()));
                kv_row(ui, "Origin", match dev.origin {
                    DeviceOrigin::Detected => "Detected (read-only HID scan)",
                });
                kv_row(ui, "Catalog source", &spec.catalog_source);
                kv_row(ui, "Auto TX ID", &format!("0x{:02X}", app.engine.tx_for(spec.pid)));
                ui.add_space(6.0);
                ui.label(h3("Live-read values"));
                match dev.firmware {
                    Some(fw) => kv_row(ui, "Firmware", &format!("{}.{}.{}.{}", fw.0, fw.1, fw.2, fw.3)),
                    None => kv_row(ui, "Firmware", "not queried yet"),
                }
                match &dev.serial {
                    Some(s) => kv_row(ui, "Serial", s),
                    None => kv_row(ui, "Serial", "not queried yet"),
                }
                match dev.device_mode {
                    Some(m) => kv_row(ui, "Device mode", &format!("0x{m:02X}")),
                    None => kv_row(ui, "Device mode", "not queried yet"),
                }
                match dev.battery {
                    Some((pct, charging)) => kv_row(ui, "Battery", &format!("{pct}%{}", if charging { " Â· charging" } else { "" })),
                    None => kv_row(ui, "Battery", "not queried yet"),
                }
                ui.label(note(ui, "Query info reads live values from the detected device. Nothing is simulated."));
            });
            cols[1].vertical(|ui| {
                ui.label(h3("Capabilities from catalog facts"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for (tag, tc) in cap_badges(&spec.capabilities) {
                        badge(ui, tag, tc);
                    }
                });
                ui.add_space(8.0);
                ui.label(h3("HID interfaces"));
                if dev.interfaces.is_empty() {
                    ui.label(note(ui, "No HID interface paths were reported for this device."));
                } else {
                    for (i, path) in dev.interfaces.iter().enumerate() {
                        let meta = app.engine.interfaces.iter().find(|x| &x.device_path == path).map(|x| format!("usage 0x{:04X}:0x{:04X} Â· feature {} B Â· out {} B Â· in {} B", x.usage_page, x.usage, x.feature_report_len, x.output_report_len, x.input_report_len)).unwrap_or_else(|| short_path(path));
                        ui.horizontal(|ui| {
                            badge(ui, &format!("#{}", i + 1), if i == dev.selected_interface { ACCENT } else { MUTED });
                            ui.add(egui::Label::new(RichText::new(meta).size(11.0).color(TEXT_DIM).monospace()).truncate()).on_hover_text(path);
                        });
                    }
                    ui.label(note(ui, "Collections are enumerated with SetupAPI. A handle opens only for live queries or writes to a detected device; audio endpoints stay closed while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON."));
                }
                ui.add_space(8.0);
                ui.label(h3("Compatibility notes"));
                if spec.category.is_audio() {
                    ui.label(body("Audio-category device: Audio Guard skips live HID writes and Windows audio endpoint access while it is ON (off by default). Synapsis never opens audio streams."));
                }
                if spec.pid == 0x056C || spec.pid == 0x056B {
                    ui.label(body("Kraken V4 facts come from the official Razer manifest: 9-LED ring, Chroma Studio support, THX Spatial Audio, stereo lighting; base model has no Sensa haptics."));
                    ui.label(body("Kraken V4 live audio: EQ presets and custom 10-band EQ (0x13/0x93, 0x15/0x95), microphone EQ presets (0x16/0x96), sidetone (0x18/0x19, 0x98/0x99), game/chat balance (0xE5/0xE4), microphone mute (0x55/0xE9) and wireless timeout (0xAC on the dongle) use the 64-byte HID channel. HID 0x1E reads the firmware speaker EQ status set by 0x9E; Synapse calls it SpeakerPresetEQStatus (FW EQ) and disables the firmware EQ while THX Spatial Audio is on. Playback and microphone volume/mute use Windows audio endpoints, which stay closed while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON. THX Spatial Audio, Bass Boost, Sound Normalization, Voice Clarity, mic voice clarity, mic high-pass filter, mic preview, mic noise cancellation, mic sensitivity and mic volume normalization use the THX V3 native API on the Kraken V4 container and capture endpoint."));
                    ui.label(body("Kraken V4 uses the 64-byte report-0x02 command format on vendor collection usage page 0xFF14. Lighting, firmware, serial and battery use that path. Select the 0xFF14 collection in the interface list if a command reports the wrong collection."));
                }
                if spec.capabilities.analog {
                    ui.label(body("Analog keyboard: Rapid Trigger, Snap Tap and per-key actuation use the public analog remap layout (class 0x02, id 0x12). Verify on hardware before relying on live timing."));
                }
                if spec.catalog_source.contains("Unknown") {
                    ui.label(body("This PID is not in the 284-model catalog. Synapsis created a generic device entry. Use Driver Lab to probe supported report classes, or update the catalog facts."));
                }
            });
        });
    });
    let _ = (key, app);
    let _ = driver::safety_summary;
}
