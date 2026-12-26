//! Devices: My Devices fleet, catalog browser, add-by-PID and the per-device editor.

use eframe::egui::{self, Align, Align2, Button, Color32, ComboBox, CornerRadius, Frame, Layout, Margin, Response, RichText, Sense, Stroke, Vec2};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, DevicesTab, Page, RuntimeDevice, SynapsisApp};
use crate::core::catalog;
use crate::core::lighting::quick_frame;
use crate::core::model::*;
use crate::driver::{self, LogLevel};

fn cap_badges(caps: &Capabilities) -> Vec<(&'static str, Color32)> {
    let mut v = Vec::new();
    if caps.lighting {
        v.push(("LIGHTING", magenta()));
    }
    if caps.per_key {
        v.push(("PER-KEY", cyan()));
    }
    if caps.dpi {
        v.push(("DPI", accent()));
    }
    if caps.remap {
        v.push(("REMAP", purple()));
    }
    if !caps.polling_rates.is_empty() {
        v.push(("POLLING", cyan()));
    }
    if caps.wireless {
        v.push(("WIRELESS", amber()));
    }
    if caps.audio {
        v.push(("AUDIO", magenta()));
    }
    if caps.spatial_audio {
        v.push(("SPATIAL", magenta()));
    }
    if caps.haptics {
        v.push(("SENSA HD", magenta()));
    }
    if caps.rapid_trigger {
        v.push(("RAPID TRIGGER", amber()));
    }
    if caps.analog {
        v.push(("ANALOG", amber()));
    }
    if caps.battery {
        v.push(("BATTERY", accent()));
    }
    if caps.microphone {
        v.push(("MIC", magenta()));
    }
    if caps.scroll_wheel {
        v.push(("SCROLL WHEEL", text_dim()));
    }
    if caps.calibration {
        v.push(("CALIBRATION", text_dim()));
    }
    if caps.hypershift {
        v.push(("HYPERSHIFT", purple()));
    }
    if caps.game_mode {
        v.push(("GAME MODE", text_dim()));
    }
    v
}

/// Zone count printed for a device: the real hardware zones for the Ornata V3 (10), otherwise
/// the preview mesh size the rest of the app shows.
fn shown_zones(spec: &DeviceSpec) -> usize {
    if driver::is_ornata_v3(spec) {
        spec.capabilities.zones.max(1) as usize
    } else {
        spec.mesh_zones()
    }
}

fn origin_label(origin: DeviceOrigin) -> (&'static str, Color32) {
    match origin {
        DeviceOrigin::Detected => ("DETECTED", accent()),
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
        "Detected Razer, Logitech and RedDragon devices and a Razer catalog. Scans are read-only and never write to a device.",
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
                (accent(), Stroke::NONE, on_accent())
            } else {
                (Color32::TRANSPARENT, Stroke::NONE, text_dim())
            };
            let label_text = match tab {
                DevicesTab::Mine => format!("{}  ({})", tab.label().to_ascii_uppercase(), app.listed_devices().len()),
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
            let detected = app.listed_devices().len();
            if let Some(access_note) = driver::platform::hid_access_note() {
                banner(ui, amber(), "HID permission denied", &access_note);
                ui.add_space(8.0);
            }
            if detected == 0 {
                banner(
                    ui,
                    amber(),
                    "No supported device found.",
                    "Connect a Razer, Logitech or RedDragon device, then press Rescan HID. The scan is read-only.",
                );
            } else {
                let _ = detected;
                ui.label(note(ui, "Devices found by the read-only HID scan, one card per device. The Device Catalog tab is reference information."));
            }
            ui.add_space(10.0);
            let devices = app.listed_devices();
            if devices.is_empty() {
                empty_state(
                    ui,
                    "No supported device found",
                    "Check the USB cable and device power, then press Rescan HID.",
                );
            }
            let gap = 12.0;
            // Card grid: two columns in every design; the full-width Adrenalin layout fits a
            // three-column tile grid on a wide window.
            let cols: usize = if ui.available_width() > 980.0 {
                if super::theme::chrome() == super::theme::Chrome::TopNav && ui.available_width() >= 1240.0 { 3 } else { 2 }
            } else {
                1
            };
            let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            for row in devices.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for dev in row {
                        device_card(app, ui, dev, card_w, &mut open_key);
                    }
                });
                ui.add_space(gap);
            }
        }
        DevicesTab::Catalog => {
            let mut search = app.catalog_search.clone();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("SEARCH").size(10.0).strong().color(muted_fg()));
                if ui.add(egui::TextEdit::singleline(&mut search).hint_text("Name or PID, e.g. Basilisk or 028D").desired_width(320.0)).changed() {
                    app.catalog_search = search.clone();
                }
                ui.label(RichText::new("·").size(12.0).color(border()));
                let mut cat = app.catalog_category;
                if ui.add(egui::Button::new(RichText::new("All").size(12.0).color(if cat.is_none() { accent() } else { text_dim() })).fill(if cat.is_none() { card_selected() } else { surface_2() }).stroke(Stroke::new(1.0_f32, if cat.is_none() { accent() } else { border() })).corner_radius(7)).clicked() {
                    app.catalog_category = None;
                }
                for c in DeviceCategory::all() {
                    let selected = cat == Some(c);
                    if ui.add(egui::Button::new(RichText::new(c.label()).size(12.0).color(if selected { accent() } else { text_dim() })).fill(if selected { card_selected() } else { surface_2() }).stroke(Stroke::new(1.0_f32, if selected { accent() } else { border() })).corner_radius(7)).clicked() {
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
                    badge(ui, "CATALOG FACTS · OPENRAZER TABLES + RAZER MANIFEST", muted_fg());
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
                            .fill(surface())
                            .stroke(Stroke::new(1.0_f32, border()))
                            .corner_radius(CornerRadius::same(soft_radius()))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width(card_w - 24.0);
                                ui.horizontal(|ui| {
                                    badge(ui, cat.tag(), cyan());
                                    ui.vertical(|ui| {
                                        ui.add(egui::Label::new(RichText::new(name).size(12.5).strong().color(ink())).truncate());
                                        ui.label(RichText::new(format!("{} · 0x{:04X}", cat.label(), pid)).size(10.5).color(muted_fg()).monospace());
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if *already {
                                            badge(ui, "IN MY DEVICES", muted_fg());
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
// Device card (one tidy card per device, same layout for every brand)
// ---------------------------------------------------------------------------

const CARD_PICTURE_H: f32 = 118.0;
const CARD_TAGS_H: f32 = 56.0;

/// Capability tags for a list card: the same real capabilities each brand showed before,
/// without the colour coding, so the cards stay calm and readable.
fn card_capability_tags(dev: &RuntimeDevice) -> Vec<&'static str> {
    let spec = &dev.spec;
    match spec.brand {
        Brand::Razer => cap_badges(&spec.capabilities).into_iter().take(6).map(|(t, _)| t).collect(),
        Brand::Logitech => {
            let usable = dev.brand_data.as_ref().and_then(|b| b.logitech.as_ref()).map(|l| l.onboard_usable).unwrap_or(false);
            super::brand_pages::cap_chips(&spec.capabilities)
                .into_iter()
                .map(|(t, _)| t)
                .filter(|t| *t != "ONBOARD MEMORY" || usable)
                .collect()
        }
        Brand::RedDragon => super::brand_pages::cap_chips(&spec.capabilities).into_iter().map(|(t, _)| t).collect(),
    }
}

/// Neutral capability chip used on the device cards. A button (not a frame badge) so a wrapped
/// tag row moves the whole chip to the next line on a narrow card instead of breaking the text.
fn tag_chip(ui: &mut egui::Ui, text: &str) {
    let dim = text_dim();
    ui.add(
        egui::Button::new(RichText::new(text).size(11.5).strong().color(dim))
            .fill(alpha(dim, 26))
            .stroke(Stroke::new(1.0_f32, alpha(dim, 110)))
            .corner_radius(CornerRadius::same(badge_radius()))
            .min_size(egui::vec2(0.0, 21.0))
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}

/// One device card. Every brand uses this same structure: name + DETECTED, brand / PID /
/// category, connection state, light-zone preview, capability tags and the Open device button.
fn device_card(app: &SynapsisApp, ui: &mut egui::Ui, dev: &RuntimeDevice, card_w: f32, open_key: &mut Option<String>) {
    let spec = &dev.spec;
    let settings = app.data.settings_for_device_ref(&dev.key, spec);
    let display_name = settings.display_name(spec).to_string();
    let conn = dev.connection_label();
    let colors = quick_frame(spec, &settings.lighting.effect, settings.lighting.brightness, app.anim_time);
    ui.vertical(|ui| {
        ui.set_width(card_w);
        Frame::new()
            .fill(surface())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(CornerRadius::same(soft_radius()))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width((card_w - 38.0).max(120.0));
                // Title row.
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(RichText::new(&display_name).size(15.0).strong().color(ink())).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, col) = origin_label(dev.origin);
                        badge(ui, label, col);
                    });
                });
                ui.add_space(6.0);
                // Brand, PID and category.
                ui.horizontal(|ui| {
                    let bl = spec.brand.label().to_ascii_uppercase();
                    badge(ui, bl.as_str(), super::brand_pages::brand_color(spec.brand));
                    tiny_tag(ui, spec.pid_label().as_str(), cyan());
                    ui.label(RichText::new(format!("· {}", spec.category.label())).size(11.5).color(muted_fg()));
                });
                ui.add_space(6.0);
                // Connection state.
                ui.horizontal(|ui| {
                    status_dot(ui, true, &conn);
                    if let Some((pct, charging)) = dev.battery {
                        ui.label(RichText::new(format!("· battery {pct}%{}", if charging { " +" } else { "" })).size(11.5).color(amber()));
                    }
                });
                ui.add_space(10.0);
                // Device picture: the generic type picture for this device (keyboard, mouse,
                // headset, dock, mouse pad, microphone, speaker or plain device), drawn in code
                // with the current effect colours as lighting accents.
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    let w = (ui.available_width() - 10.0).max(20.0);
                    super::device_art::device_picture(ui, spec, &colors, egui::vec2(w, CARD_PICTURE_H));
                });
                ui.add_space(14.0);
                // Capability tags. A fixed-height block keeps the footer at the same place on
                // every card, even when one card has fewer tags.
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), CARD_TAGS_H), egui::Layout::top_down(egui::Align::Min), |ui| {
                    let tags = card_capability_tags(dev);
                    if tags.is_empty() {
                        ui.label(note(ui, "Information only. No setting control is exposed for this device."));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                            for tag in tags {
                                tag_chip(ui, tag);
                            }
                        });
                    }
                });
                ui.add_space(2.0);
                // Footer: the one link to the device page, plus the zone and HID counts.
                ui.horizontal(|ui| {
                    if primary_button(ui, "Open device").on_hover_text("Open this device page. Settings apply automatically when you change them.").clicked() {
                        *open_key = Some(dev.key.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} zones · {} HID path(s)", shown_zones(&spec), dev.interfaces.len())).size(10.5).color(muted_fg()));
                    });
                });
            });
    });
}

// ---------------------------------------------------------------------------
// Detail view
// ---------------------------------------------------------------------------

fn detail_ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let Some(mut dev) = app.selected_runtime().cloned() else { return };
    if dev.spec.brand != Brand::Razer {
        super::brand_pages::detail_ui(app, ui, &dev);
        return;
    }
    let key = dev.key.clone();
    let spec = dev.spec.clone();
    let header_name = app.data.device_display_name(&key, &spec);
    let mut back = false;
    let mut query = false;
    let mut push = false;
    let mut battery_read = false;
    // Kraken V4: Razer Synapse device layout (device strip + SOUND / ENHANCEMENT / MIC /
    // LIGHTING / POWER / DEMO / INFO). No debug header or HID selector sits above the
    // strip: device info, battery and lighting push live in their own tabs.
    if crate::driver::k64_pid_supported(spec.pid) {
        // Read-only battery query once per visit so the device strip shows the real percent
        // (GET 0x21 battery, GET 0x2A charging) as in Razer Synapse.
        if spec.capabilities.battery && dev.battery.is_none() {
            let tried_id = egui::Id::new(("kraken_battery_try", key.as_str()));
            let already = ui.memory(|m| m.data.get_temp::<bool>(tried_id).unwrap_or(false));
            if !already {
                ui.memory_mut(|m| m.data.insert_temp(tried_id, true));
                if let Ok((pct, charging)) = app.query_battery_key(&key) {
                    dev.battery = Some((pct, charging));
                    if let Some(d) = app.device_mut(&key) {
                        d.battery = Some((pct, charging));
                    }
                }
            }
        }
        let mut query = false;
        let mut battery_read = false;
        let push = false;
        kraken_detail_ui(app, ui, &key, &spec, &mut dev, &mut query, &mut battery_read);
        finish_detail_actions(app, &key, query, battery_read, push);
        return;
    }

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
            ui.label(RichText::new(format!("DEVICES / {}", spec.category.label().to_ascii_uppercase())).size(10.0).strong().color(accent()));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&header_name).size(24.0).strong().color(ink()));
                let (ol, oc) = origin_label(dev.origin);
                badge(ui, ol, oc);
                if spec.category.is_audio() {
                    if app.data.settings.audio_guard {
                        badge(ui, "AUDIO GUARD ON", amber());
                    } else {
                        badge(ui, "AUDIO DEVICE", cyan());
                    }
                } else {
                    badge(ui, spec.category.tag(), cyan());
                }
            });
            ui.label(body(format!("{} · {} LED layout · {} zones · {}", spec.pid_label(), spec.layout.label(), shown_zones(&spec), spec.catalog_source)));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if secondary_button(ui, "Query info").on_hover_text("Read firmware, serial and device mode from the device. This is a read-only query and changes no setting.").clicked() {
                query = true;
            }
            if spec.capabilities.battery && secondary_button(ui, "Read battery").on_hover_text("Read the battery percent and charging state from the device. This is a read-only query.").clicked() {
                battery_read = true;
            }
        });
    });
    let _ = header_push_reason;
    if back {
        app.device_detail = false;
        return;
    }

    ui.add_space(8.0);

    // Interface selector for detected hardware
    if dev.interfaces.len() > 1 {
        let iface_labels: Vec<String> = dev.interfaces.iter().enumerate().map(|(i, path)| match app.engine.interfaces.iter().find(|x| &x.device_path == path) {
            Some(x) => format!(
                "#{} · usage 0x{:04X}:0x{:04X} · feature {} B · out {} B",
                i + 1, x.usage_page, x.usage, x.feature_report_len, x.output_report_len
            ),
            None => format!("#{} · {}", i + 1, short_path(path)),
        }).collect();
        Frame::new()
            .fill(surface())
            .stroke(Stroke::new(1.0_f32, border_soft()))
            .corner_radius(CornerRadius::same(soft_radius()))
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

    // Summary hero (non-Kraken models)
    let settings_preview = app.data.settings_for_device_ref(&key, &spec);
    let colors = quick_frame(&spec, &settings_preview.lighting.effect, settings_preview.lighting.brightness, app.anim_time);
    Frame::new()
        .fill(surface())
        .stroke(Stroke::new(1.0_f32, border()))
        .corner_radius(CornerRadius::same(soft_radius()))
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
                    ui.label(RichText::new(format!("{} · {}% brightness", active.effect.kind.label(), active.brightness)).size(13.0).strong().color(ink()));
                    let dpi = settings_preview.performance.dpi_stages.get(settings_preview.performance.active_dpi_stage).copied().unwrap_or(1600);
                    ui.label(body(format!(
                        "{}{}{}",
                        if spec.capabilities.dpi { format!("{} DPI · ", dpi) } else { String::new() },
                        if spec.capabilities.polling_rates.is_empty() { String::new() } else { format!("{} Hz polling · ", settings_preview.performance.polling_rate) },
                        if driver::is_ornata_v3(&spec) {
                            format!("{} lighting zones", spec.capabilities.zones)
                        } else {
                            format!("{} control(s) mapped", settings_preview.controls.len())
                        }
                    )));
                    ui.horizontal_wrapped(|ui| {
                        if driver::is_ornata_v3(&spec) {
                            badge(ui, "READ-BACK VERIFIED", cyan());
                            ui.label(note(ui, "90-byte protocol from public OpenRazer facts; tested on a real Razer Ornata V3 (firmware 2.2) on this PC. Every lighting write is read back from the keyboard."));
                        } else {
                            badge(ui, "UNTESTED ON HARDWARE", amber());
                            ui.label(note(ui, "90-byte protocol from public OpenRazer facts. Only the Kraken V4 is tested live on this PC."));
                        }
                    });
                    if let Some(fw) = dev.firmware {
                        ui.label(note(ui, &format!("Firmware {}.{}.{}.{} · serial {}", fw.0, fw.1, fw.2, fw.3, dev.serial.clone().unwrap_or_default())));
                    }
                    if let Some((pct, charging)) = dev.battery {
                        ui.label(RichText::new(format!("Battery {pct}%{}", if charging { " · charging" } else { "" })).size(12.5).strong().color(if pct < 20 { red() } else { accent() }));
                    }
                    ui.label(note(ui, &format!("Detected device · {} HID collection(s) · TX ID 0x{:02X}", dev.interfaces.len(), app.engine.tx_for(spec.pid))));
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
            let (fill, fg) = if selected { (accent(), on_accent()) } else { (Color32::TRANSPARENT, text_dim()) };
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
        DeviceDetailTab::Indicators => {}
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

/// Razer-style outline pill (green outline + green text when selected, dark pill otherwise).
fn razer_outline_pill(ui: &mut egui::Ui, text: &str, selected: bool, min_w: f32) -> Response {
    let (fill, stroke, fg) = if selected {
        (card_selected(), Stroke::new(1.2_f32, accent()), accent())
    } else {
        (soft_fill(), Stroke::new(1.0_f32, border()), text_dim())
    };
    ui.add(
                        Button::new(RichText::new(text.to_ascii_uppercase()).size(12.0).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(14)
            .min_size(Vec2::new(min_w, 28.0)),
    )
}

/// Razer-style outline choice row: returns true when the selection changed.
fn razer_choice<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for (opt, text) in options {
            let selected = *value == *opt;
            if razer_outline_pill(ui, text, selected, 0.0).clicked() && !selected {
                *value = *opt;
                changed = true;
            }
        }
    });
    changed
}

/// Razer-style selectable option box (GAME / MOVIE / MUSIC / CUSTOM etc.).
fn razer_option_box(ui: &mut egui::Ui, text: &str, selected: bool, width: f32) -> Response {
    let (fill, stroke, fg) = if selected {
        (card_selected(), Stroke::new(1.2_f32, accent()), accent())
    } else {
        (soft_fill(), Stroke::new(1.0_f32, border()), text_dim())
    };
    ui.add(
                        Button::new(RichText::new(text.to_ascii_uppercase()).size(12.0).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(4)
            .min_size(Vec2::new(width, 30.0)),
    )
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
    // Back to the device list (the Kraken V4 detail has no other route back to My Devices).
    if secondary_button(ui, "< Back to My Devices").on_hover_text("Back to My Devices").clicked() {
        app.device_detail = false;
        app.power_synced_key.clear();
        app.power_pending = false;
        app.power_read_error = None;
        return;
    }
    ui.add_space(6.0);
    let unlinked_dongle = spec.pid == 0x056C
        && dev.probe.as_ref().and_then(|p| p.stop_reason.as_ref()).is_some();
    let profile_name = app.data.active_profile().name.clone();
    let mut clicked: Option<u8> = None;
    let mut go_profiles = false;
    // Razer device strip: flat on the page body, profile block on the left, pill tabs
    // centred, battery percent and help mark on the right.
    let total_w = ui.available_width();
    let left_w = 250.0_f32;
    let right_w = 170.0_f32;
    let centre_w = (total_w - left_w - right_w - 16.0).max(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
        // Left: profile block (click opens Profiles)
        let left_resp = ui.allocate_ui_with_layout(Vec2::new(left_w, 34.0), Layout::left_to_right(Align::Center), |ui| {
            let (mark, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
            let c = mark.center();
            ui.painter().circle_filled(c, 12.0, soft_fill());
            ui.painter().circle_stroke(c, 11.0, Stroke::new(1.5_f32, accent()));
            let initial = profile_name.chars().next().unwrap_or('D').to_ascii_uppercase().to_string();
            ui.painter().text(c, Align2::CENTER_CENTER, initial, egui::FontId::proportional(11.0), ink());
            ui.label(RichText::new(&profile_name).size(12.5).strong().color(ink()));
            // Small drawn chevron, as in the Razer profile dropdown.
            let (chev, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
            let p = ui.painter();
            let m = chev.center();
            p.line_segment([egui::pos2(m.x - 3.5, m.y - 1.5), egui::pos2(m.x, m.y + 2.0)], Stroke::new(1.4_f32, muted_fg()));
            p.line_segment([egui::pos2(m.x, m.y + 2.0), egui::pos2(m.x + 3.5, m.y - 1.5)], Stroke::new(1.4_f32, muted_fg()));
            ui.label(RichText::new("...").size(12.0).color(muted_fg()));
        });
        let left_click = ui.interact(
            left_resp.response.rect,
            ui.id().with(("kraken_profile_block", key)),
            Sense::click(),
        );
        if left_click
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Active profile. Click to open Profiles.")
            .clicked()
        {
            go_profiles = true;
        }
        // Centre: pill tabs
        ui.allocate_ui_with_layout(Vec2::new(centre_w, 34.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
            let tab_w = 82.0_f32;
            let tabs_w = tabs.len() as f32 * tab_w + (tabs.len() as f32 - 1.0) * 6.0;
            ui.add_space(((centre_w - tabs_w) * 0.5).max(0.0));
            for (name, idx) in tabs {
                let selected = active == idx;
                let (fill, fg) = if selected { (accent(), on_accent()) } else { (Color32::TRANSPARENT, text_dim()) };
                if ui
                    .add(
                        Button::new(RichText::new(name).size(11.5).strong().color(fg))
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(15)
                            .min_size(Vec2::new(tab_w, 30.0)),
                    )
                    .clicked()
                    && !selected
                {
                    clicked = Some(idx);
                }
            }
        });
        // Right: battery percent and icon, then help mark
        ui.allocate_ui_with_layout(Vec2::new(right_w, 34.0), Layout::right_to_left(Align::Center), |ui| {
            help_dot(ui, "Battery level from HID GET 0x21; charging state from GET 0x2A.");
            if let Some((pct, charging)) = dev.battery {
                let (br, _) = ui.allocate_exact_size(Vec2::new(22.0, 11.0), Sense::hover());
                let p = ui.painter();
                p.rect_stroke(br, CornerRadius::same(2), Stroke::new(1.2_f32, muted_fg()), egui::StrokeKind::Inside);
                p.rect_filled(egui::Rect::from_min_size(br.min + Vec2::new(1.5, 1.5), Vec2::new(4.0, br.height() - 3.0)), CornerRadius::same(1), muted_fg());
                let inner_w = (br.width() - 6.0) * (pct as f32 / 100.0).clamp(0.0, 1.0);
                p.rect_filled(egui::Rect::from_min_size(br.min + Vec2::new(3.0, 3.0), Vec2::new(inner_w.max(1.0), br.height() - 6.0)), CornerRadius::same(1), if pct < 20 { red() } else { accent() });
                ui.label(RichText::new(format!("{pct} %", )).size(12.0).strong().color(ink()));
                if charging {
                    let (bolt, _) = ui.allocate_exact_size(Vec2::new(10.0, 12.0), Sense::hover());
                    let c = bolt.center();
                    let tri = vec![egui::pos2(c.x + 1.5, c.y - 6.0), egui::pos2(c.x - 3.0, c.y + 1.0), egui::pos2(c.x + 0.5, c.y + 1.0), egui::pos2(c.x - 1.5, c.y + 6.0), egui::pos2(c.x + 3.0, c.y - 1.0), egui::pos2(c.x - 0.5, c.y - 1.0)];
                    ui.painter().add(egui::Shape::convex_polygon(tri, accent(), Stroke::NONE));
                }
            } else {
                ui.label(RichText::new("-- %").size(12.0).color(muted_fg()));
            }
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
    if go_profiles {
        app.navigate(Page::Profiles);
    }
    // Leaving the POWER tab forgets the GET 0x2C sync, so the next open reads the headset
    // value again. Leaving Devices is handled in SynapsisApp::navigate.
    let active_now = match app.device_tab {
        DeviceDetailTab::Audio => sub,
        DeviceDetailTab::Mic => 2,
        DeviceDetailTab::Lighting => 3,
        DeviceDetailTab::Info => 6,
        _ => 0,
    };
    if active_now != 4 && app.power_synced_key == key {
        app.power_synced_key.clear();
        app.power_pending = false;
        app.power_read_error = None;
    }
    if unlinked_dongle {
        banner(
            ui,
            amber(),
            "NO HEADSET LINKED TO THE DONGLE",
            "GET 0x20 reports no linked headset. Lighting and playback Audio/THX settings stay in the active profile and are queued; the queue sends them when the headset links. Microphone settings and the wireless power saving timeout are saved but not queued: apply them after the headset links.",
        );
        ui.add_space(8.0);
    }
    ui.add_space(12.0);

    match app.device_tab {
        DeviceDetailTab::Audio => match sub {
            1 => enhancement_view(app, ui, key, spec),
            4 => power_view(app, ui, key, spec, dev, battery_read),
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
        .fill(surface())
        .stroke(Stroke::new(1.0_f32, border()))
        .corner_radius(CornerRadius::same(soft_radius()))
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
    let ornata = driver::is_ornata_v3(spec);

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
                ui.label(note(ui, "Changes apply to the device automatically as soon as you change them. The preview updates as you edit."));
            });
            ui.add_space(12.0);
            if k64 || ornata {
                // SWITCH OFF LIGHTING: this build has no sleep-lighting or idle-dim command for
                // Kraken V4 or the Ornata V3, so the row is left out (no dead control).
            } else {
                card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 40.0);
                    card_heading_row(ui, "SWITCH OFF LIGHTING", "Profile only: this build sends no idle-dim or sleep-lighting command.");
                    ui.label(RichText::new("Profile only: this build sends no idle-dim or sleep-lighting command. Controls are disabled.").size(11.0).color(amber()));
                    ui.add_enabled_ui(false, |ui| {
                        let mut idle = settings.lighting.idle_dim_seconds as u32;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Dim after").size(12.0).color(text_dim()));
                            let idle_reason = "Profile only: this build sends no idle-dim or sleep-lighting command.";
                            if ui.add(egui::DragValue::new(&mut idle).range(0..=3600).suffix(" s").speed(5)).on_disabled_hover_text(idle_reason).changed() {
                                settings.lighting.idle_dim_seconds = idle as u16;
                                changed = true;
                            }
                            ui.label(RichText::new("to").size(12.0).color(muted_fg()));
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
                if ornata {
                    ui.label(note(ui, &format!("{} hardware zone(s) · {}% brightness", spec.capabilities.zones, settings.lighting.brightness)));
                } else {
                    ui.label(note(ui, &format!("{} LEDs · {} hardware zone(s) · {}% brightness", spec.mesh_zones(), spec.capabilities.zones, settings.lighting.brightness)));
                }
            });
        });

        ui.add_space(14.0);

        ui.vertical(|ui| {
            ui.set_width(right_w);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                card_heading_row(ui, "EFFECTS", "Choose the lighting effect and tune its colours and speed.");
                ui.add_space(2.0);
                if k64 {
                    // Kraken V4 effect list: all 12 real effects. No protocol badge on the page; details are in the help tip.
                } else if driver::is_keyboard_or_mouse(spec) {
                    match driver::device_facts(spec).and_then(|f| f.lighting) {
                        Some(l) if l.extended => {
                            badge(ui, "EXTENDED MATRIX", cyan());
                        }
                        Some(_) => {
                            badge(ui, "STANDARD MATRIX", muted_fg());
                        }
                        None => {
                            badge(ui, "NO CONFIRMED LIGHTING COMMAND", amber());
                        }
                    }
                } else {
                    let ext = driver::uses_extended_matrix(spec);
                    badge(ui, if ext { "EXTENDED MATRIX" } else { "STANDARD MATRIX" }, if ext { cyan() } else { muted_fg() });
                }
                ui.add_space(6.0);

                // Quick effects list: one click picks a full preset, like Razer's Quick Effects.
                ui.label(label("QUICK EFFECTS"));
                let mut quick: Option<EffectKind> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for k in driver::lighting_effect_choices(spec) {
                        let selected = settings.lighting.effect.kind == k;
                        let b = egui::Button::new(RichText::new(k.label()).size(11.5).color(if selected { on_accent() } else { ink() }))
                            .fill(if selected { accent() } else { surface_2() })
                            .stroke(if selected { Stroke::NONE } else { Stroke::new(1.0_f32, border()) })
                            .corner_radius(4)
                            .min_size(egui::vec2(0.0, 24.0));
                        if ui.add(b).clicked() {
                            quick = Some(k);
                        }
                    }
                });
                if let Some(k) = quick {
                    let brightness = settings.lighting.brightness;
                    settings.lighting.effect = EffectSpec::preset(k);
                    settings.lighting.enabled = true;
                    settings.lighting.brightness = brightness;
                    changed = true;
                }
                ui.add_space(6.0);

                // Round 20: saved Studio effects, selectable here and pushed with one click.
                // The Ornata V3 has no custom-frame path, so the section is left out for it
                // instead of showing a button that cannot send.
                if driver::lighting_studio_entry_available(spec) {
                    ui.label(label("STUDIO SAVED EFFECTS"));
                    let saved_scenes = app.data.studio.saved.clone();
                    if saved_scenes.is_empty() {
                        ui.label(note(ui, "No saved Studio effects yet. Paint one in Chroma Studio, press Save effect, then pick it here."));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            for sc in &saved_scenes {
                                let label_txt = format!("{} · {} painted", sc.name, sc.painted_count());
                                if secondary_button(ui, &label_txt).on_hover_text("Push this saved Studio effect to the headset now").clicked() {
                                    app.push_saved_scene_key(key, sc);
                                }
                            }
                        });
                        ui.label(note(ui, "Click a saved Studio effect to push it to this device now: the saved layers plus the paint strokes exactly as painted."));
                    }
                    ui.add_space(6.0);
                }

                ui.label(label("EFFECT"));
                let old_kind = settings.lighting.effect.kind;
                let mut kind = old_kind;
                ComboBox::from_id_salt("detail_effect_kind").selected_text(RichText::new(kind.label()).size(12.5).color(ink())).width(ui.available_width()).show_ui(ui, |ui| {
                    for k in driver::lighting_effect_choices(spec) {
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
                // Colour pickers only for values the renderer reads: Static; Breathing /
                // Starlight / Reactive (with their own Two colours / fade checkbox so a second
                // picker is shown only when it is live); and the two-colour effects. Starlight
                // had two primary pickers and Wave showed a picker it ignored before.
                if matches!(k, EffectKind::Static | EffectKind::Breathing | EffectKind::Reactive | EffectKind::Starlight) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label(if matches!(k, EffectKind::Breathing | EffectKind::Starlight) { "COLOURS" } else { "PRIMARY" }));
                        let breathing_random = k == EffectKind::Breathing && fx.params.random_color;
                        if !breathing_random && ui.color_edit_button_srgb(&mut fx.params.color1).changed() {
                            changed = true;
                        }
                        match k {
                            EffectKind::Breathing | EffectKind::Starlight => {
                                if ui.checkbox(&mut fx.params.two_colors, "Two colours").changed() {
                                    changed = true;
                                }
                                if k == EffectKind::Breathing && ui.checkbox(&mut fx.params.random_color, "Random").changed() {
                                    changed = true;
                                }
                                if fx.params.two_colors && !breathing_random && ui.color_edit_button_srgb(&mut fx.params.color2).changed() {
                                    changed = true;
                                }
                                if breathing_random {
                                    ui.label(note(ui, "Random colour uses new colours each breath and ignores the pickers."));
                                }
                            }
                            EffectKind::Reactive => {
                                if ui.checkbox(&mut fx.params.two_colors, "Fade from primary colour to a reactive colour").changed() {
                                    changed = true;
                                }
                                if fx.params.two_colors && ui.color_edit_button_srgb(&mut fx.params.color2).changed() {
                                    changed = true;
                                }
                            }
                            _ => {}
                        }
                    });
                }
                if matches!(k, EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph | EffectKind::Ripple | EffectKind::Fire) {
                    ui.horizontal(|ui| {
                        ui.label(label("COLOURS"));
                        if ui.color_edit_button_srgb(&mut fx.params.color1).changed() {
                            changed = true;
                        }
                        if ui.color_edit_button_srgb(&mut fx.params.color2).changed() {
                            changed = true;
                        }
                    });
                }
                if k64 {
                    let text = if k == EffectKind::Off {
                        "Off sends a dark frame."
                    } else if k == EffectKind::Static {
                        "Static is one direct 9-LED colour frame. It does not move."
                    } else {
                        "Push sends frame #0, then streams fresh 9-LED frames at 25 fps while you stay on this page. The stream stops when the effect or a setting changes, you leave the page, or the app closes."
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
                // Every animated effect uses params.speed in the lighting engine (including
                // Spectrum, Wheel and Reactive); Off and Static do not move. The Ornata V3
                // firmware runs Breathing, Spectrum and Wave at a fixed speed and takes no
                // speed byte, so that slider is left out for it instead of being dead.
                if !matches!(k, EffectKind::Off | EffectKind::Static) {
                    if ornata {
                        ui.add_space(4.0);
                        ui.label(note(ui, "Breathing, Spectrum and Wave run at the keyboard's fixed speed."));
                    } else {
                        ui.add_space(4.0);
                        ui.label(RichText::new("SPEED").size(10.5).strong().color(muted_fg()));
                        let mut speed = fx.params.speed as f32;
                        if razer_slider(ui, &mut speed, 0.2, 3.0, 360.0, "0.2", "3.0", 1) {
                            fx.params.speed = speed.clamp(0.2, 3.0);
                            changed = true;
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if driver::lighting_studio_entry_available(spec)
                        && secondary_button(ui, "LAUNCH CHROMA STUDIO").on_hover_text("Open the Chroma Studio page to stack effects and paint LEDs.").clicked()
                    {
                        open_effects = true;
                    }
                    if ghost_button(ui, "Reset effect").on_hover_text("Reset the effect tuning on this page to the default values.").clicked() {
                        reset = true;
                    }
                });
                let _ = push_reason;
                if let Some(app_in_use) = app.chroma_apps.first() {
                    ui.add_space(6.0);
                    divider(ui);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("App in use: {} (Chroma Apps)", app_in_use.name)).size(12.0).color(text_dim()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            help_dot(ui, "A Chroma SDK app is controlling lighting now. Synapsis lighting controls are paused until it stops.");
                        });
                    });
                }
                ui.add_space(6.0);
                divider(ui);
                if k64 {
                    ui.horizontal(|ui| {
                        ui.label(label("PROTOCOL"));
                        help_dot(ui, "Kraken V4 64-byte protocol on vendor collection 0xFF14: frame #0 selects Static (0xC0, mode 0x01) and brightness (0xC1); direct 9-LED RGB frames (class 0x0F, id 0x03) stream every 40 ms; the first push of a session also sends connect (0x02) and Force Chroma (0xE8).");
                        let status_path = app.interface_for(key).map(|i| i.device_path);
                        if let Some(status) = app.engine.kraken_stream_status_for(spec.pid, status_path.as_deref()) {
                            ui.label(RichText::new(status).size(11.5).strong().color(accent()));
                        }
                    });
                    let interface = app.interface_for(key);
                    let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
                    ui.label(note(ui, if interface.is_some() && live { "Live mode: Push sends HID reports to the selected interface." } else if interface.is_some() { "Live HID transport is unavailable on this OS." } else { "No HID interface path is selected for this device; nothing can be sent." }));
                    ui.label(note(ui, "24-byte model protocol rows and effects the headset cannot show are left out. Effect changes are sent automatically; the preview never sends."));
                } else {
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
                ui.label(RichText::new(text).size(11.5).color(text_dim()));
                if ornata {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "READ-BACK VERIFIED", cyan());
                        ui.label(note(ui, "Checked on a real Razer Ornata V3 (firmware 2.2): the effect and brightness GETs answered, every lighting write from this page is read back from the keyboard, and the read-back matched while the Razer Synapse services were running. If the keyboard does not apply a change, Synapsis reports that instead of claiming success."));
                    });
                } else if !k64 {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "UNTESTED ON HARDWARE", amber());
                        ui.label(note(ui, "Frames follow public OpenRazer tables. No keyboard or mouse lighting write has been checked on live hardware here yet."));
                    });
                }
                ui.add_space(6.0);
                let status_path = app.interface_for(key).map(|i| i.device_path);
                if let Some(status) = app.engine.kraken_stream_status_for(spec.pid, status_path.as_deref()) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(status).size(11.5).strong().color(accent()));
                }
                let interface = app.interface_for(key);
                let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
                ui.label(note(ui, if interface.is_some() && live { "Live mode: Push sends HID reports to the selected interface." } else if interface.is_some() { "Live HID transport is unavailable on this OS." } else { "No HID interface path is selected for this device; nothing can be sent." }));
                }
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
        // The button says Chroma Studio, so open Chroma Studio on this device.
        app.studio_target = key.to_string();
        app.navigate(Page::Studio);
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
                    badge(ui, "NOT SUPPORTED ON KRAKEN V4", amber());
                });
            });
            let _ = wireless;
            banner(ui, amber(), "No DPI or polling commands for Kraken V4.", "The Kraken V4 64-byte HID protocol in this build has no published DPI, polling or game-mode command, so no controls are shown. The wireless power saving timeout (GET 0x2C reads, SET 0xAC writes, wired 0x056B or dongle 0x056C) is on the POWER tab of this device.");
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
                if ghost_button(ui, "Reset").on_hover_text("Reset performance values on this page to their defaults. The change is sent to the device automatically.").clicked() {
                    reset = true;
                }
            });
        });
        ui.label(body(if crate::driver::k64_pid_supported(spec.pid) {
            "Kraken V4 performance fields stay in the profile. This build sends no DPI, polling or power commands to it."
        } else {
            "Changes apply to the device automatically as soon as you change them. Each control writes only its own setting and reads it back."
        }));
        let _ = (push_reason, read_dpi, read_stages, read_polling, push);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            badge(ui, "UNTESTED ON HARDWARE", amber());
            ui.label(note(ui, "DPI, polling and power frames follow public OpenRazer facts. No mouse or keyboard has been tested live on this PC yet."));
        });
        ui.add_space(4.0);
        divider(ui);

        // DPI
        if caps.dpi {
            let facts = driver::device_facts(spec);
            let dpi_max = facts.map(|f| f.dpi_max as u32).filter(|m| *m >= 100).unwrap_or(50_000);
            let dpi_min = 100u32;
            if dpi_stage_editor(ui, &mut perf.dpi_stages, &mut perf.active_dpi_stage, dpi_min, dpi_max, 50, 5, true) {
                changed = true;
            }
            ui.add_space(4.0);
            ui.label(note(ui, &format!("Range {dpi_min}–{dpi_max} DPI from the device facts · slider step 50 DPI · type an exact value in the EXACT DPI box. Each change sends only its own DPI report.")));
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
                        (card_selected(), Stroke::new(1.0_f32, accent()), accent())
                    } else {
                        (surface_2(), Stroke::new(1.0_f32, border()), text_dim())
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
            ui.label(RichText::new("Profile only: this build sends no lift-off, surface, acceleration, Smart Reel or scroll-mode command. Controls are disabled.").size(11.0).color(amber()));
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
                ui.label(RichText::new("Profile only: this build sends no game-mode, Hypershift, Rapid Trigger or Snap Tap command. Controls are disabled.").size(11.0).color(amber()));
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
        ui.label(RichText::new("Profile only: this build sends no onboard-profile-count or lighting-idle command for this model. Those two controls are disabled; SLEEP below sends the idle timeout where OpenRazer lists it.").size(11.0).color(amber()));
        ui.add_enabled_ui(false, |ui| {
            ui.columns(2, |cols| {
                cols[0].horizontal(|ui| {
                    ui.label(label("ONBOARD PROFILES"));
                    let power_reason = "Profile only: this build sends no onboard-profile-count command.";
                    if ui.add(egui::DragValue::new(&mut perf.onboard_profiles).range(1..=caps.onboard_profiles.max(1))).on_disabled_hover_text(power_reason).changed() {
                        changed = true;
                    }
                });
                cols[1].horizontal(|ui| {
                    ui.label(label("IDLE LIGHTING"));
                    if ui.add(egui::DragValue::new(&mut perf.idle_lighting_minutes).range(1..=60).suffix(" min")).on_disabled_hover_text("Profile only: this build sends no lighting-idle command.").changed() {
                        changed = true;
                    }
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(label("SLEEP"));
            if idle_ok {
                if ui.add(egui::DragValue::new(&mut perf.sleep_minutes).range(1..=15).suffix(" min")).changed() {
                    changed = true;
                }
            } else {
                ui.add_enabled(false, egui::DragValue::new(&mut perf.sleep_minutes).range(1..=15).suffix(" min")).on_disabled_hover_text("No published sleep or idle-time command for this model.");
                ui.label(RichText::new("Not sent: no published sleep command for this model.").size(11.0).color(amber()));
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
                    ui.label(RichText::new("Not sent: no published low-battery command for this model.").size(11.0).color(amber()));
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
        banner(ui, cyan(), "Profile-first design.", "If a model rejects a command, the guard logs the reply and nothing else is guessed. Controls disabled above cannot be sent for this model; nothing is sent for them.");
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
                    badge(ui, "NOT SUPPORTED ON KRAKEN V4", amber());
                });
            });
            banner(ui, amber(), "No button remap command for Kraken V4.", "The Kraken V4 64-byte HID protocol in this build has no published button or button-remap command, so no button map is shown. Macros still play through Windows keyboard and mouse input from the Macros page.");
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
                badge(ui, &format!("PROFILE SLOT {profile_slot}"), cyan());
                badge(ui, if spec.capabilities.remap { "REMAP SUPPORTED" } else { "PROFILE-ONLY" }, if spec.capabilities.remap { accent() } else { amber() });
                badge(ui, "UNTESTED ON HARDWARE", amber());
            });
        });
        ui.label(body("Changes save to this profile and apply to the device automatically as soon as you change them. Each binding sends only its own class 0x02 remap record: mouse buttons use id 0x0C, keyboard keys use id 0x0D, and analog keyboards use id 0x12 with actuation and reset points."));
        ui.add_space(4.0);
        banner(ui, amber(), "Compatibility note.", "Only controls with a published hardware slot can be sent. Handset, controller and media controls stay profile-only. Key IDs follow the public Razer key-numbering layout, so verify unusual keys on your exact model.");
        ui.add_space(8.0);

        if settings.controls.is_empty() {
            empty_state(ui, "No controls", "This device has no control map in the profile.");
        }

        for (i, binding) in settings.controls.iter_mut().enumerate() {
            let before_action = binding.action.clone();
            let before_hyp = binding.hypershift;
            Frame::new()
                .fill(sidebar())
                .stroke(Stroke::new(1.0_f32, border_soft()))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(120.0);
                            ui.label(RichText::new(&binding.label).size(12.5).strong().color(ink()));
                            ui.label(RichText::new(if binding.hardware_code == 0 { "profile only".to_string() } else { format!("slot 0x{:02X}", binding.hardware_code) }).size(10.5).color(if binding.hardware_code == 0 { muted_fg() } else { cyan() }).monospace());
                        });
                        let lock_reason = "Locked to its factory action; this control cannot be remapped.";
                        let editable = !binding.locked;
                        ui.add_enabled_ui(editable, |ui| {
                            if spec.capabilities.hypershift {
                                let mut hyp = binding.hypershift;
                                if ui.add(egui::Button::new(RichText::new(if hyp { "HYPERSHIFT" } else { "BASE LAYER" }).size(10.5).strong().color(if hyp { purple() } else { muted_fg() })).fill(if hyp { soft_fill() } else { surface_2() }).stroke(Stroke::new(1.0_f32, if hyp { purple() } else { border() })).corner_radius(6)).on_hover_text("Toggle between base layer and Hypershift layer").on_disabled_hover_text(lock_reason).clicked() {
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
                                badge(ui, "MACRO MISSING", amber());
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let _ = lock_reason;
                        });
                    });
                    if binding.locked && binding.hardware_code != 0 {
                        ui.label(note(ui, &format!("{} stays locked to its factory action.", binding.label)));
                    } else if matches!(binding.action, MappingAction::Default) && binding.hardware_code != 0 {
                        ui.label(note(ui, "Default action keeps the factory binding in the profile; it sends nothing to the device."));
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
                amber(),
                "Audio Guard is ON.",
                "Changes are not sent: no HID audio commands are sent and Windows audio endpoints are not opened while Audio Guard is ON. Turn Audio Guard off in Settings to apply changes.",
            );
        } else {
            banner(ui, amber(), "Windows endpoints paused.", reason);
        }
    }
}

fn audio_status_box(app: &SynapsisApp, ui: &mut egui::Ui, key: &str) {
    if let Some((status_key, ok, msg)) = app.audio_status.clone() {
        if status_key == key {
            ui.add_space(8.0);
            let (color, title) = if ok {
                (accent(), "LAST RESULT")
            } else if msg.contains("no linked headset") {
                (red(), "NO HEADSET LINKED TO DONGLE")
            } else if msg.to_ascii_lowercase().contains("did not answer") {
                (red(), "HEADSET DID NOT ANSWER")
            } else {
                (red(), "ACTION STOPPED")
            };
            Frame::new()
                .fill(sidebar())
                .stroke(Stroke::new(1.0_f32, color))
                .corner_radius(CornerRadius::same(soft_radius()))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(title).size(10.5).strong().color(color));
                    ui.label(body(msg));
                });
        }
    }
}

fn open_windows_sound_properties() {
    let mut cmd = std::process::Command::new("control.exe");
    cmd.arg("mmsys.cpl");
    let _ = crate::win_proc::hidden(cmd).spawn();
}

/// Open the Windows Volume Mixer (Settings > System > Sound > Volume mixer).
fn open_windows_volume_mixer() {
    let mut cmd = std::process::Command::new("explorer.exe");
    cmd.arg("ms-settings:apps-volume");
    let _ = crate::win_proc::hidden(cmd).spawn();
}

fn sound_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_levels = false;
    let mut read_hid = false;
    let mut reset_eq = false;
    let mut open_sounds = false;
    let mut open_mixer = false;
    let mut open_linked = false;
    let mut write_playback_levels = false;
    let endpoint_block = app.engine.audio_endpoint_block(&app.data);
    let endpoint_map = crate::driver::audio_endpoints::endpoint_pid_supported(spec.pid);
    let thx_ok = crate::driver::thx::thx_available()
        && app
            .device(key)
            .and_then(|d| d.probe.clone())
            .map(|p| p.thx_container.is_some())
            .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let audio_guard_on = app.data.settings.audio_guard;
    let endpoints_paused = endpoint_block.is_some();
    let is_wireless = spec.capabilities.wireless;
    let a = &mut settings.audio;
    let mut spatial = a.spatial_audio;

    // Hero band: dotted canvas with the drawn headset and the STEREO / THX SPATIAL AUDIO switch.
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(340.0, 130.0), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, CornerRadius::same(soft_radius()), input_bg());
            let mut yy = rect.top() + 10.0;
            while yy < rect.bottom() - 4.0 {
                let mut xx = rect.left() + 10.0;
                while xx < rect.right() - 4.0 {
                    p.circle_filled(egui::pos2(xx, yy), 1.0, border_soft());
                    xx += 14.0;
                }
                yy += 14.0;
            }
            let c = rect.center();
            let arc = egui::Rect::from_center_size(egui::pos2(c.x, c.y - 4.0), Vec2::new(96.0, 92.0));
            p.rect_stroke(arc, CornerRadius::same(44), Stroke::new(1.5_f32, muted_fg()), egui::StrokeKind::Inside);
            for dx in [-46.0_f32, 46.0] {
                let cup = egui::Rect::from_center_size(egui::pos2(c.x + dx, c.y + 18.0), Vec2::new(24.0, 42.0));
                p.rect_filled(cup, CornerRadius::same(9), soft_fill());
                p.rect_stroke(cup, CornerRadius::same(9), Stroke::new(1.5_f32, muted_fg()), egui::StrokeKind::Inside);
            }
            let mic = egui::Rect::from_center_size(egui::pos2(c.x + 58.0, c.y + 24.0), Vec2::new(14.0, 30.0));
            p.rect_filled(mic, CornerRadius::same(7), soft_fill());
            p.rect_stroke(mic, CornerRadius::same(7), Stroke::new(1.5_f32, accent()), egui::StrokeKind::Inside);
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("Switch Audio EQ").size(18.0).strong().color(ink()));
                ui.label(note(ui, "Choose stereo or THX Spatial Audio for this headset."));
                ui.add_space(8.0);
                if thx_ok {
                    if razer_choice(ui, &mut spatial, &[(false, "STEREO"), (true, "THX SPATIAL AUDIO")]) {
                        a.spatial_audio = spatial;
                        changed = true;
                    }
                } else {
                    badge(ui, "STEREO", accent());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                let tip = if thx_ok {
                    "THX Spatial Audio uses the THX V3 native API with HID 0x9E/0x1E firmware speaker EQ status sync. The switch writes the profile value and reads it back with the THX V3 getter immediately; the DEMO tab can preview it directly."
                } else if !crate::driver::thx::thx_available() {
                    "THX V3 audio processing needs the Windows THX library and is not available on Linux. This headset stays in stereo here; use its own surround mode or PipeWire/PulseAudio effects."
                } else if crate::driver::thx::thx_supported_pid(spec.pid) {
                    "The THX V3 container was not found on this PC, so the THX controls are hidden. This headset supports THX Spatial Audio; start Razer THX Spatial Audio (or its service) and rescan HID."
                } else {
                    "THX Spatial Audio is not available for this device. Stereo only."
                };
                help_dot(ui, tip);
            });
        });
    });
    ui.add_space(10.0);
    kraken_endpoint_banners(app, ui, &endpoint_block);
    if endpoint_block.is_some() {
        ui.add_space(6.0);
    }

    // AUDIO EQUALIZER card: preset boxes, green curve graph, band sliders.
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            card_heading(ui, "AUDIO EQUALIZER");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                help_dot(ui, "10-band EQ from 31 Hz to 16 kHz, -12 dB to +12 dB. Preset changes send 0x93 and band changes send 0x95, each with GET read-back. Changes are sent automatically when you change them.");
                if ghost_button(ui, "Reset").clicked() {
                    reset_eq = true;
                }
            });
        });
        ui.label(note(ui, "Choose a preset or move a band. The curve shows the bands last read from the headset or edited here."));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
            for (p, text) in [(EqPreset::Game, "GAME"), (EqPreset::Movie, "MOVIE"), (EqPreset::Music, "MUSIC"), (EqPreset::Custom, "CUSTOM")] {
                let selected = a.eq_preset == p;
                if razer_option_box(ui, text, selected, 112.0).clicked() && !selected {
                    a.eq_preset = p;
                    changed = true;
                }
            }
        });
        ui.add_space(8.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 168.0), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, CornerRadius::same(soft_radius()), input_bg());
        p.rect_stroke(rect, CornerRadius::same(soft_radius()), Stroke::new(1.0_f32, border_soft()), egui::StrokeKind::Inside);
        let gx0 = rect.left() + 18.0;
        let gx1 = rect.right() - 46.0;
        let gy0 = rect.top() + 10.0;
        let gy1 = rect.bottom() - 24.0;
        for (db, label) in [(12i32, "+12"), (6, "+6"), (0, "0"), (-6, "-6"), (-12, "-12")] {
            let y = gy0 + (12.0 - db as f32) / 24.0 * (gy1 - gy0);
            let col = if db == 0 { border() } else { border() };
            p.line_segment([egui::pos2(gx0, y), egui::pos2(gx1, y)], Stroke::new(1.0_f32, col));
            p.text(egui::pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, label, egui::FontId::proportional(9.5), muted_fg());
        }
        let n = a.eq_bands.len().max(1);
        let band_x = |i: usize| gx0 + (gx1 - gx0) * (i as f32 / (n as f32 - 1.0).max(1.0));
        let band_y = |v: f32| gy0 + (12.0 - v.clamp(-12.0, 12.0)) / 24.0 * (gy1 - gy0);
        let points: Vec<egui::Pos2> = a.eq_bands.iter().enumerate().map(|(i, v)| egui::pos2(band_x(i), band_y(*v))).collect();
        for i in 0..n {
            p.text(egui::pos2(band_x(i), rect.bottom() - 5.0), Align2::CENTER_BOTTOM, EQ_FREQUENCIES[i], egui::FontId::proportional(9.0), muted_fg());
        }
        if points.len() >= 2 {
            p.add(egui::Shape::line(points.clone(), Stroke::new(2.0_f32, accent())));
        }
        for pt in &points {
            p.circle_filled(*pt, 3.5, accent());
            p.circle_filled(*pt, 1.4, input_bg());
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
            for (i, val) in a.eq_bands.iter_mut().enumerate() {
                ui.vertical(|ui| {
                    let mut v = *val as f64;
                    if ui
                        .add(egui::Slider::new(&mut v, -12.0..=12.0).vertical().show_value(false))
                        .on_hover_text(format!("{} Hz", EQ_FREQUENCIES[i]))
                        .changed()
                    {
                        *val = v as f32;
                        a.eq_preset = EqPreset::Custom;
                        changed = true;
                    }
                });
            }
        });
        ui.label(note(ui, "Moving a band switches the preset to Custom. The three named presets select the firmware preset only; the curve above is the custom 10-band EQ."));
    });
    ui.add_space(10.0);

    let total = ui.available_width();
    let col_w = ((total - 12.0) / 2.0).floor();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "VOLUME", "Playback volume for the Kraken V4 Game endpoint in Windows (0..100). Read Windows levels fills it; the slider and Mute playback write the endpoint.");
                if endpoint_map {
                    if endpoints_paused {
                        ui.label(RichText::new(format!("Volume and Mute playback are disabled now: {}. They do not save or send a new value until the endpoint is available.", endpoint_block.as_deref().unwrap_or("Windows audio endpoints are paused"))).size(11.5).color(amber()));
                    }
                    let vol_ui = ui.add_enabled_ui(!endpoints_paused, |ui| {
                        let mut vol = a.master_volume as f32;
                        if razer_slider(ui, &mut vol, 0.0, 100.0, ui.available_width(), "0", "100", 0) {
                            a.master_volume = vol.round().clamp(0.0, 100.0) as u8;
                            changed = true;
                            write_playback_levels = true;
                        }
                        ui.add_space(4.0);
                        if razer_toggle(ui, &mut a.master_muted, "Mute playback") {
                            changed = true;
                            write_playback_levels = true;
                        }
                    });
                    if let Some(reason) = &endpoint_block {
                        vol_ui.response.on_disabled_hover_text(reason);
                    }
                    ui.label(note(ui, "This slider and Mute playback write the playback endpoint only. Other settings never change Windows volume or mute. They are disabled under Audio Guard or while a game or fullscreen app is detected."));
                } else {
                    ui.label(note(ui, "Playback volume and mute are not mapped for this model in this build. No controls are shown."));
                }
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "GAME/CHAT BALANCE", "Move between game audio and chat audio: 0 = full chat, 10 = middle, 20 = full game. A change writes SET 0xE4 and reads the same value back with GET 0xE5.");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MORE CHAT").size(9.5).strong().color(muted_fg()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("MORE GAME").size(9.5).strong().color(muted_fg()));
                    });
                });
                let mut bal = a.game_chat_hw as i32;
                if razer_slider_i32(ui, &mut bal, 0, 20, ui.available_width(), "0", "20") {
                    a.game_chat_hw = bal.clamp(0, 20) as u8;
                    changed = true;
                }
            });
        });
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "SOUND PROPERTIES", if cfg!(windows) { "Open the Windows Sound control panel to change playback and recording devices." } else { "Playback and recording devices are managed by PipeWire/PulseAudio on Linux." });
                if endpoint_map {
                    ui.horizontal_wrapped(|ui| {
                        if cfg!(windows) {
                            if secondary_button(ui, "Open Windows Sound Properties").clicked() {
                                open_sounds = true;
                            }
                            if secondary_button(ui, "Open Volume Mixer").clicked() {
                                open_mixer = true;
                            }
                        } else {
                            ui.label(note(ui, "This Synapsis build writes the Kraken V4 sink and source directly in PulseAudio/PipeWire. Open your desktop sound settings (for example pavucontrol or GNOME Settings > Sound) to change default devices, profiles and per-app mixing."));
                        }
                    });
                    if cfg!(windows) {
                        ui.label(note(ui, "Sound Properties opens the classic Windows Sound dialog (control.exe mmsys.cpl); Volume Mixer opens Windows Settings > System > Sound > Volume mixer."));
                    }
                } else {
                    ui.label(note(ui, "Windows sound properties are not mapped for this model."));
                }
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "GAME PROFILES", "Games linked to profiles. Each row shows the audio of the profile that switches in for that game.");
                let games = app.data.linked_games.clone();
                if games.is_empty() {
                    ui.label(note(ui, "No linked games yet. Add one on the Linked Games page."));
                } else {
                    for g in games.iter().take(6) {
                        let prof = app.data.profiles.iter().find(|p| p.id == g.profile_id).map(|p| p.name.clone()).unwrap_or_else(|| "Default".into());
                        let prof_audio = app.data.profiles.iter().find(|p| p.id == g.profile_id).and_then(|p| p.device_settings.get(key)).map(|ds| ds.audio.clone());
                        let summary = match prof_audio {
                            Some(au) => format!(" · EQ {} · game/chat {}", au.eq_preset.label(), au.game_chat_hw),
                            None => String::new(),
                        };
                        ui.label(body(format!("{} ({}) -> profile {}{}", g.name, g.exe, prof, summary)));
                    }
                }
                ui.add_space(4.0);
                if secondary_button(ui, "Add Games & Programs").clicked() {
                    open_linked = true;
                }
                ui.label(note(ui, "Per-game audio overrides (the Razer Follow Existing Audio EQ / THX rows) are not implemented in this build; a linked game switches the whole profile instead."));
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                let _ = (apply, read_hid, read_levels, endpoints_paused);
                card_heading_row(ui, "AUTO-APPLY", "Changes apply automatically as soon as you change them. Each control writes only its own setting with read-back. No Apply or Read buttons are needed.");
                ui.label(note(ui, "EQ and game/chat changes send only their own report. THX controls use one setter each. Windows volume/mute are written only by their own slider or mute control."));
                ui.label(note(ui, if is_wireless {
                    "Live path: wireless dongle 0x056C. HID EQ + THX V3."
                } else {
                    "Live path: wired 0x056B. HID EQ + THX V3."
                }));
                audio_status_box(app, ui, key);
            });
        });
    });

    if reset_eq {
        for b in a.eq_bands.iter_mut() {
            *b = 0.0;
        }
        a.eq_preset = EqPreset::Custom;
        changed = true;
        app.info("EQ reset to flat (Custom). The change is written and read back now.");
    }
    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    let _ = write_playback_levels;
    if open_sounds {
        open_windows_sound_properties();
    }
    if open_mixer {
        open_windows_volume_mixer();
        app.engine.log(LogLevel::Info, "Opened Windows Volume Mixer (ms-settings:apps-volume).");
    }
    if open_linked {
        app.navigate(Page::Linked);
    }
    let _ = (apply, read_levels);
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn enhancement_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut apply = false;
    let mut read_hid = false;
    let thx_ok = crate::driver::thx::thx_available()
        && app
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
            ui.label(note(ui, if !crate::driver::thx::thx_available() { "THX V3 audio processing (surround, mic noise cancellation, mic sensitivity, volume normalisation) needs the Windows THX library and is not available on Linux. No controls are shown; use the headset's own surround mode or PipeWire/PulseAudio effects instead. HID headset settings such as EQ, game/chat balance and mic mute still work." } else if crate::driver::thx::thx_supported_pid(spec.pid) { "The THX V3 container was not found on this PC. This headset supports THX audio enhancements, but no controls are shown until the THX Spatial Audio service is available." } else { "THX V3 audio enhancements are not available for this device in this build. No controls are shown." }));
        });
        return;
    }

    let sel_id = egui::Id::new(("kraken_enh", key));
    let mut sel: u8 = ui.memory_mut(|m| m.data.get_temp::<u8>(sel_id)).unwrap_or(1);
    let col_w = (ui.available_width() * 0.5).clamp(420.0, 620.0);

    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "AUDIO ENHANCEMENT", "THX V3 render enhancers: Bass Boost, Sound Normalization and Voice Clarity. Each change writes its own setter and reads back with the getter.");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for (idx, text) in [(0u8, "SOUND NORMALIZATION"), (1, "BASS BOOST"), (2, "VOICE CLARITY")] {
                        if razer_outline_pill(ui, text, sel == idx, 0.0).clicked() && sel != idx {
                            sel = idx;
                            ui.memory_mut(|m| m.data.insert_temp(sel_id, sel));
                        }
                    }
                });
                ui.add_space(8.0);
                let (enabled, level, name, desc) = match sel {
                    0 => (&mut a.sound_normalization, &mut a.sound_normalization_level, "Sound Normalization", "Evens out loud and quiet sounds."),
                    1 => (&mut a.bass_boost, &mut a.bass_boost_level, "Bass Boost", "Adds bass boost. Synapsis default level 55."),
                    _ => (&mut a.voice_clarity, &mut a.voice_clarity_level, "Voice Clarity", "Improves speech clarity. Synapsis default level 55."),
                };
                if razer_toggle(ui, enabled, name) {
                    changed = true;
                }
                ui.add_space(6.0);
                let mut v = *level as f32;
                if razer_slider(ui, &mut v, 0.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                    *level = v.round().clamp(0.0, 100.0) as u8;
                    changed = true;
                }
                ui.label(note(ui, desc));
                ui.label(note(ui, "THX V3 render API: Get/SetRenderBassBoost, Get/SetRenderNormalization and Get/SetRenderVocalClarity with their level getters/setters (0..100). Each change reads the same value back with the getter."));
                ui.add_space(8.0);
                let _ = (apply, read_hid, audio_guard_on);
                ui.label(note(ui, "Changes apply automatically as soon as you change them. Each THX control uses its own setter and read-back. Microphone voice clarity, high-pass filter, mic preview, noise cancellation, sensitivity and volume normalization are on the MIC tab."));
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
        app.push_audio_key_render(key);
    }
    if read_hid {
        app.read_audio_hid_key(key);
    }
}

fn power_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec, dev: &mut RuntimeDevice, battery_read: &mut bool) {
    let unlinked_dongle = spec.pid == 0x056C
        && dev.probe.as_ref().and_then(|p| p.stop_reason.as_ref()).is_some();
    // Every entry to the POWER tab (first open, tab re-entry, sidebar return, device switch)
    // reads the headset with HID GET 0x2C (read-only) and shows the value the device really has.
    if app.power_synced_key != key {
        let read_result = app.sync_wireless_timeout_key(key);
        let saved_now = app.data.settings_for_device(key, spec).audio.wireless_timeout_min;
        app.power_synced_key = key.to_string();
        app.power_confirmed = saved_now;
        app.power_pending = false;
        app.power_read_error = read_result.err();
    }
    let mut confirmed = app.power_confirmed;
    let mut pending = app.power_pending;
    let read_error = app.power_read_error.clone();
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let mut changed = false;
    let mut send = false;
    let mut read_hid = false;
    let audio_guard_on = app.data.settings.audio_guard;
    let a = &mut settings.audio;
    let total = ui.available_width();
    let col_w = 760.0_f32.min(total);
    // The controls need a successful GET 0x2C read, no Audio Guard and a linked headset when a
    // 0x056C dongle is the open device.
    let block_text: Option<String> = if audio_guard_on {
        Some("Audio Guard is ON in Settings. The slider and toggle are disabled; turn Audio Guard off to change the timeout.".into())
    } else if unlinked_dongle {
        Some("No headset is linked to the 0x056C dongle. The timeout cannot be read or written until the headset links.".into())
    } else if let Some(err) = &read_error {
        Some(format!("Not read from the headset: {err}"))
    } else {
        None
    };
    let controls_enabled = block_text.is_none();

    ui.horizontal(|ui| {
        ui.add_space(((total - col_w) * 0.5).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "WIRELESS POWER SAVING", "Device will turn off after this many minutes of inactivity when running on battery. Read with HID GET 0x2C; written with HID SET 0xAC (frame bytes 00 ac 00 01 <minutes>, status 0x02) and checked with a GET 0x2C read-back on wired 0x056B and through the 0x056C dongle.");
                let mut on = a.wireless_timeout_min != 0;
                let toggle = ui.add_enabled_ui(controls_enabled, |ui| razer_toggle(ui, &mut on, ""));
                if toggle.inner {
                    a.wireless_timeout_min = if on { 15 } else { 0 };
                    changed = true;
                    send = true;
                }
                if let Some(why) = &block_text {
                    toggle.response.on_disabled_hover_text(why.clone());
                }
                ui.label(RichText::new("Device will turn off after (mins) of inactivity when running on battery.").size(12.5).color(text_dim()));
                ui.add_space(8.0);
                if a.wireless_timeout_min != 0 {
                    let mut t = a.wireless_timeout_min as i32;
                    let slider = ui.add_enabled_ui(controls_enabled, |ui| razer_slider_i32_commit(ui, &mut t, 15, 60, 360.0, "15", "60"));
                    let (s_changed, s_commit) = slider.inner;
                    if s_changed {
                        a.wireless_timeout_min = t.clamp(15, 60) as u8;
                        changed = true;
                        pending = true;
                    }
                    if s_commit && pending {
                        send = true;
                        pending = false;
                    }
                    if let Some(why) = &block_text {
                        slider.response.on_disabled_hover_text(why.clone());
                    }
                } else {
                    ui.label(note(ui, "Off: the headset stays on until the battery runs out."));
                }
                if let Some(why) = &block_text {
                    ui.label(RichText::new(why).size(11.5).color(amber()));
                }
                ui.label(note(ui, "0 = off, or 15 to 60 minutes. A change is sent when you release the slider or click the toggle: SET 0xAC must be accepted (status 0x02) and the value must match the GET 0x2C read-back. The same command is sent to the wired 0x056B headset and through the 0x056C dongle. Other controls and profile loads never write this value."));
                let _ = (read_hid, audio_guard_on);
                ui.label(note(ui, "Changes apply automatically when you release the slider or click the toggle. If a write is refused, the control is reset to the value read back from the headset."));
                audio_status_box(app, ui, key);
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "BATTERY", "Battery percent comes from HID GET 0x21; charging state comes from GET 0x2A when the headset reports it.");
                ui.horizontal(|ui| {
                    match dev.battery {
                        Some((pct, charging)) => {
                            ui.label(RichText::new(format!("{pct} %")).size(22.0).strong().color(if pct < 20 { red() } else { accent() }));
                            ui.label(RichText::new(if charging { "Charging" } else { "On battery" }).size(12.5).color(text_dim()));
                        }
                        None => {
                            ui.label(note(ui, "No battery reading yet. Press Read battery."));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, "Read battery").on_hover_text("Read the battery percent and charging state from the device. This is a read-only query.").clicked() {
                            *battery_read = true;
                        }
                    });
                });
            });
        });
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if send {
        confirmed = app.push_wireless_timeout_key(key, confirmed);
        app.power_confirmed = confirmed;
        app.power_pending = false;
        let ok = app.audio_status.as_ref().map(|(k, ok, _)| k == key && *ok).unwrap_or(false);
        if ok {
            app.power_read_error = None;
        }
    } else if changed {
        app.power_pending = pending;
    }
    if read_hid {
        app.read_audio_hid_key(key);
        let ok = app.audio_status.as_ref().map(|(k, ok, _)| k == key && *ok).unwrap_or(false);
        confirmed = app.data.settings_for_device(key, spec).audio.wireless_timeout_min;
        app.power_confirmed = confirmed;
        app.power_pending = false;
        app.power_read_error = if ok {
            None
        } else {
            Some(app.audio_status.as_ref().filter(|(k, _, _)| k == key).map(|(_, _, m)| m.clone()).unwrap_or_else(|| "Read failed.".into()))
        };
    }
}

fn demo_view(app: &mut SynapsisApp, ui: &mut egui::Ui, key: &str, spec: &DeviceSpec) {
    let mut settings = app.data.settings_for_device(key, spec).clone();
    let thx_ok = crate::driver::thx::thx_available()
        && app
            .device(key)
            .and_then(|d| d.probe.clone())
            .map(|p| p.thx_container.is_some())
            .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let mut spatial = settings.audio.spatial_audio;
    let mut changed = false;
    let mut apply_now = false;
    let mut demo_clicked = false;
    let audio_guard_on = app.data.settings.audio_guard;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            if thx_ok {
                let choice = ui.add_enabled_ui(!audio_guard_on, |ui| {
                    razer_choice(ui, &mut spatial, &[(false, "STEREO"), (true, "THX SPATIAL AUDIO")])
                });
                if choice.inner {
                    changed = true;
                    apply_now = true;
                }
                if audio_guard_on {
                    choice.response.on_disabled_hover_text("Audio Guard is ON in Settings. Turn it off to change THX Spatial Audio.");
                }
            } else {
                badge(ui, "STEREO", accent());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                help_dot(ui, "Switching here writes only THX Spatial Audio to the headset (THX V3 spatial control with HID 0x9E/0x1E speaker EQ status) and reads it back. Bass boost, sound normalization, voice clarity, EQ, microphone and volume settings are not changed.");
            });
        });
        if thx_ok && audio_guard_on {
            ui.label(note(ui, "Audio Guard is ON in Settings. The STEREO / THX switch is disabled."));
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Experience the difference.").size(22.0).color(ink()));
            ui.add_space(8.0);
            let (rect, play_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(820.0), 260.0), Sense::click());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, CornerRadius::same(soft_radius()), input_bg());
            p.rect_stroke(rect, CornerRadius::same(soft_radius()), Stroke::new(1.0_f32, border_soft()), egui::StrokeKind::Inside);
            let c = rect.center();
            p.circle_filled(c, 44.0, soft_fill());
            p.circle_stroke(c, 44.0, Stroke::new(2.0_f32, accent()));
            let tri = vec![egui::pos2(c.x - 9.0, c.y - 14.0), egui::pos2(c.x - 9.0, c.y + 14.0), egui::pos2(c.x + 15.0, c.y)];
            p.add(egui::Shape::convex_polygon(tri, accent(), Stroke::NONE));
            p.text(egui::pos2(c.x, rect.bottom() - 22.0), Align2::CENTER_CENTER, "THX SPATIAL AUDIO DEMO", egui::FontId::proportional(11.0), muted_fg());
            if play_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                demo_clicked = true;
            }
            ui.add_space(4.0);
            ui.label(note(ui, "The demo video is not part of this build. The switch above writes only THX Spatial Audio to the headset; other audio settings are not changed."));
        });
    });
    if changed {
        settings.audio.spatial_audio = spatial;
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    if apply_now {
        app.push_thx_render_key(key);
    }
    if demo_clicked {
        app.info("The THX Spatial Audio demo video is not part of this build.");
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
    let endpoint_block = app.engine.audio_endpoint_block(&app.data);
    let endpoint_map = crate::driver::audio_endpoints::endpoint_pid_supported(spec.pid);
    let thx_ok = crate::driver::thx::thx_available()
        && app
            .device(key)
            .and_then(|d| d.probe.clone())
            .map(|p| p.thx_container.is_some())
            .unwrap_or_else(|| crate::driver::thx::thx_supported_pid(spec.pid));
    let audio_guard_on = app.data.settings.audio_guard;
    let endpoints_paused = endpoint_block.is_some();
    let is_wireless = spec.capabilities.wireless;
    let sel_id = egui::Id::new(("kraken_mic_enh", key));
    let mut enh: u8 = ui.memory_mut(|m| m.data.get_temp::<u8>(sel_id)).unwrap_or(0);
    let mut write_capture_levels = false;
    let a = &mut settings.audio;

    ui.label(RichText::new("MICROPHONE").size(11.0).strong().color(muted_fg()));
    ui.add_space(4.0);
    kraken_endpoint_banners(app, ui, &endpoint_block);
    if endpoint_block.is_some() {
        ui.add_space(6.0);
    }
    let total = ui.available_width();
    let col_w = ((total - 12.0) / 2.0).floor();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 0.0);
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "MICROPHONE", "Microphone input volume and mute. The Kraken V4 has no HID gain command, so mic volume and Windows mute use the real Kraken V4 Chat capture endpoint (USB Audio Class) and are set and read back; the headset mute uses HID 0x55/0xE9 with GET read-back.");
                if endpoint_map {
                    if endpoints_paused {
                        ui.label(RichText::new(format!("Microphone volume and the Windows mute toggle are disabled now: {}. They do not save or send a new value until the endpoint is available.", endpoint_block.as_deref().unwrap_or("Windows audio endpoints are paused"))).size(11.5).color(amber()));
                    }
                    let mic_ui = ui.add_enabled_ui(!endpoints_paused, |ui| {
                        let mut vol = a.mic_volume as f32;
                        if razer_slider(ui, &mut vol, 0.0, 100.0, ui.available_width(), "0", "100", 0) {
                            a.mic_volume = vol.round().clamp(0.0, 100.0) as u8;
                            changed = true;
                            write_capture_levels = true;
                        }
                        ui.add_space(4.0);
                        if razer_toggle(ui, &mut a.mic_muted, "Mute microphone in Windows") {
                            changed = true;
                            write_capture_levels = true;
                        }
                    });
                    if let Some(reason) = &endpoint_block {
                        mic_ui.response.on_disabled_hover_text(reason);
                    }
                    ui.label(note(ui, "This slider and mute toggle write the capture endpoint only and read the value back. Other settings never change Windows volume or mute. They are disabled under Audio Guard or while a game or fullscreen app is detected."));
                    ui.add_space(4.0);
                } else {
                    ui.label(note(ui, "Microphone volume and mute are not mapped for this model in this build. No controls are shown."));
                }
                if razer_toggle(ui, &mut a.mic_muted_hw, "Mute microphone on the headset (HID)") {
                    changed = true;
                }
                ui.add_space(8.0);
                if thx_ok {
                    if razer_outline_pill(ui, if a.mic_preview { "MIC PREVIEW ON" } else { "MIC PREVIEW" }, a.mic_preview, 0.0).clicked() {
                        a.mic_preview = !a.mic_preview;
                        changed = true;
                    }
                    ui.label(note(ui, "Mic preview plays the microphone back through the headset (THX V3 SetCapturePreview, read back with GetCapturePreview)."));
                }
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "MIC MONITORING", "Sidetone plays your voice back in the headset. HID SET 0x98 enable and 0x99 level; GET 0x18 and 0x19 read them back.");
                if razer_toggle(ui, &mut a.mic_sidetone, "SIDETONE") {
                    changed = true;
                }
                ui.add_space(6.0);
                // The headset takes 0..15 sidetone steps (0x99). The slider shows those steps
                // directly; the saved 0..100 percent maps to the nearest step on send.
                let steps_now = ((a.mic_sidetone_level.min(100) as u16 * 15 + 50) / 100) as u8;
                let mut steps_ui = steps_now as i32;
                if razer_slider_i32(ui, &mut steps_ui, 0, 15, 360.0, "0", "15") {
                    let steps = steps_ui.clamp(0, 15) as u16;
                    a.mic_sidetone_level = ((steps * 100 + 7) / 15).min(100) as u8;
                    changed = true;
                }
                let steps = ((a.mic_sidetone_level.min(100) as u16 * 15 + 50) / 100) as u8;
                ui.label(note(ui, &format!("{} / 15 hardware steps (0x99). The slider uses the 15 hardware steps directly.", steps)));
            });
        });
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "MIC ENHANCEMENTS", "THX V3 capture controls: volume normalization, vocal clarity, mic noise cancellation and mic sensitivity. Each change calls only its own setter and reads the same value back with the getter.");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for (idx, text) in [
                        (0u8, "VOLUME NORMALIZATION"),
                        (1, "VOCAL CLARITY"),
                        (2, "MIC NOISE CANCELLATION"),
                        (3, "MIC SENSITIVITY"),
                    ] {
                        if razer_outline_pill(ui, text, enh == idx, 0.0).clicked() && enh != idx {
                            enh = idx;
                            ui.memory_mut(|m| m.data.insert_temp(sel_id, enh));
                        }
                    }
                });
                ui.add_space(8.0);
                if !thx_ok {
                    ui.label(note(ui, if !crate::driver::thx::thx_available() { "THX V3 microphone enhancements (noise cancellation, sensitivity, volume normalisation) need the Windows THX library and are not available on Linux. No controls are shown; HID microphone mute, sidetone and the microphone volume/mute endpoint work instead." } else if crate::driver::thx::thx_supported_pid(spec.pid) { "The THX V3 container was not found on this PC. This headset supports THX capture enhancements, but no controls are shown until the THX Spatial Audio service is available." } else { "THX V3 capture enhancements are not available for this device in this build." }));
                } else {
                    match enh {
                        0 => {
                            if razer_toggle(ui, &mut a.mic_volume_normalization, "Volume Normalization") {
                                changed = true;
                            }
                            let mut v = a.mic_volume_normalization_level as f32;
                            if razer_slider(ui, &mut v, 10.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                                a.mic_volume_normalization_level = v.round().clamp(10.0, 100.0) as u8;
                                changed = true;
                            }
                            ui.label(note(ui, "Keeps the microphone level even (THX 10..100). THX V3 SetCaptureNormalization and SetCaptureNormalizationLevel, read back with the getters."));
                        }
                        1 => {
                            if razer_toggle(ui, &mut a.mic_voice_clarity, "Vocal Clarity") {
                                changed = true;
                            }
                            let mut v = a.mic_voice_clarity_level as f32;
                            if razer_slider(ui, &mut v, 0.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                                a.mic_voice_clarity_level = v.round().clamp(0.0, 100.0) as u8;
                                changed = true;
                            }
                            ui.label(note(ui, "Improves speech clarity (0..100). THX V3 SetCaptureVocalClarity and SetCaptureVocalClarityLevel, read back with the getters."));
                        }
                        2 => {
                            if razer_toggle(ui, &mut a.mic_ambient_noise_reduction, "Mic Noise Cancellation") {
                                changed = true;
                            }
                            let mut v = a.mic_anr_level as f32;
                            if razer_slider(ui, &mut v, 10.0, 100.0, 360.0, "LOW", "HIGH", 0) {
                                a.mic_anr_level = v.round().clamp(10.0, 100.0) as u8;
                                changed = true;
                            }
                            ui.label(note(ui, "Cuts background noise. UI 10..100 maps to THX 10..60 (Synapsis scaling). THX V3 SetCaptureNoiseReduction and SetCaptureNoiseReductionLevel, read back with the getters."));
                        }
                        _ => {
                            if razer_toggle(ui, &mut a.mic_sensitivity_enabled, "Mic Sensitivity") {
                                changed = true;
                            }
                            let mut v = a.mic_sensitivity as f32;
                            if razer_slider(ui, &mut v, 1.0, 5.0, 360.0, "1", "5", 0) {
                                a.mic_sensitivity = v.round().clamp(1.0, 5.0) as u8;
                                changed = true;
                            }
                            ui.label(note(ui, &format!(
                                "{} / 5 · {:.0} dB gate threshold. Steps 1..5 map to -60..-20 dB (10*n - 70). THX V3 SetCaptureVoiceGate and SetCaptureVoiceGateLevel, read back with the getters.",
                                a.mic_sensitivity,
                                crate::driver::thx::sensitivity_to_db(a.mic_sensitivity)
                            )));
                        }
                    }
                    ui.add_space(6.0);
                    divider(ui);
                    if razer_toggle(ui, &mut a.mic_highpass_filter, "High-pass filter") {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    let mut hz = a.mic_highpass_hz as f32;
                    if razer_slider(ui, &mut hz, 20.0, 400.0, 360.0, "20 Hz", "400 Hz", 0) {
                        a.mic_highpass_hz = hz.round().clamp(20.0, 400.0) as u16;
                        // Moving the frequency slider turns the real high-pass filter on too,
                        // so the setting is not stored while the device filter stays off.
                        a.mic_highpass_filter = true;
                        changed = true;
                    }
                    ui.label(note(ui, "Cuts low rumble. Moving the slider turns the filter on at that frequency (THX V3 SetCaptureHighpass + Hz level, read back with the getters)."));
                }
            });
            ui.add_space(12.0);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "MIC EQUALIZER", "Three firmware microphone presets: HID SET 0x96, GET 0x16 read-back. Custom 10-band mic EQ is not offered: the firmware rejected GET 0x17 with status 0x05 and publishes no confirmed band command.");
                let mut meq = a.mic_eq_mode;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                    for m in MicEqMode::all() {
                        let selected = meq == m;
                        if razer_option_box(ui, m.label(), selected, 132.0).clicked() && !selected {
                            meq = m;
                        }
                    }
                });
                if meq != a.mic_eq_mode {
                    a.mic_eq_mode = meq;
                    changed = true;
                }
                ui.label(note(ui, "Mic boost, Broadcast and Conference are the three presets the Kraken V4 firmware reports."));
            });
        });
    });
    ui.add_space(10.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let _ = (apply, read_hid, read_levels, endpoints_paused, audio_guard_on, thx_ok, endpoint_map);
        ui.label(note(ui, if is_wireless { "Live path: wireless dongle 0x056C." } else { "Live path: wired 0x056B." }));
        ui.label(note(ui, "Changes apply automatically as soon as you change them. Each microphone control writes only its own setting with read-back. The microphone volume slider writes one Windows endpoint volume value; no other setting and no default device is touched."));
        audio_status_box(app, ui, key);
    });

    if changed {
        settings.audio.clamp();
        let slot = app.data.settings_for_device(key, spec);
        slot.audio = settings.audio.clone();
        app.dirty();
    }
    let _ = (write_capture_levels, apply, read_levels);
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
            amber(),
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
                kv_row(ui, "LED layout", &format!("{} · {} zones", spec.layout.label(), shown_zones(spec)));
                kv_row(ui, "Origin", match dev.origin {
                    DeviceOrigin::Detected => "Detected (read-only HID scan)",
                });
                if spec.pid == 0x056B || spec.pid == 0x056C {
                    let wired = app.devices.iter().any(|d| d.spec.pid == 0x056B);
                    let dongle = app.kraken_v4_dongle().is_some();
                    let active = if wired {
                        "USB cable (0x056B) is the active link"
                    } else {
                        "wireless dongle (0x056C) is the active link"
                    };
                    kv_row(ui, "One headset", active);
                    kv_row(
                        ui,
                        "Links",
                        &format!(
                            "wire 0x056B {} · wireless dongle 0x056C {}",
                            if wired { "present" } else { "not present" },
                            if dongle { "present" } else { "not present" }
                        ),
                    );
                    ui.label(note(ui, "The USB cable and the wireless dongle are the same Kraken V4 headset. They share one set of settings in the active profile: an EQ, THX, mic, lighting, power or notification change made on one link is the same saved setting on the other link. The app pairs the two links by the Kraken V4 product family; the headset does not give a serial number that is shared across both links."));
                }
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
                    Some((pct, charging)) => kv_row(ui, "Battery", &format!("{pct}%{}", if charging { " · charging" } else { "" })),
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
                        let meta = app.engine.interfaces.iter().find(|x| &x.device_path == path).map(|x| format!("usage 0x{:04X}:0x{:04X} · feature {} B · out {} B · in {} B", x.usage_page, x.usage, x.feature_report_len, x.output_report_len, x.input_report_len)).unwrap_or_else(|| short_path(path));
                        ui.horizontal(|ui| {
                            badge(ui, &format!("#{}", i + 1), if i == dev.selected_interface { accent() } else { muted_fg() });
                            ui.add(egui::Label::new(RichText::new(meta).size(11.0).color(text_dim()).monospace()).truncate()).on_hover_text(path);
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
                    ui.label(body("Kraken V4 live audio: EQ presets and custom 10-band EQ (0x13/0x93, 0x15/0x95), microphone EQ presets (0x16/0x96), sidetone (0x18/0x19, 0x98/0x99), game/chat balance (0xE5/0xE4), microphone mute (0x55/0xE9) and the wireless power saving timeout (GET 0x2C reads, SET 0xAC writes on wired 0x056B and through the 0x056C dongle) use the 64-byte HID channel. HID 0x1E reads the firmware speaker EQ status set by 0x9E; Razer Synapse calls it SpeakerPresetEQStatus (FW EQ) and disables the firmware EQ while THX Spatial Audio is on. Playback and microphone volume/mute use Windows audio endpoints, which stay closed while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON. THX Spatial Audio, Bass Boost, Sound Normalization, Voice Clarity, mic voice clarity, mic high-pass filter, mic preview, mic noise cancellation, mic sensitivity and mic volume normalization use the THX V3 native API on the Kraken V4 container and capture endpoint."));
                    ui.label(body("Kraken V4 uses the 64-byte report-0x02 command format on vendor collection usage page 0xFF14. Lighting, firmware, serial and battery use that path. Select the 0xFF14 collection in the interface list if a command reports the wrong collection."));
                }
                if spec.capabilities.analog {
                    ui.label(body("Analog keyboard: Rapid Trigger, Snap Tap and per-key actuation use the public analog remap layout (class 0x02, id 0x12). Verify on hardware before relying on live timing."));
                }
                if driver::is_ornata_v3(spec) {
                    ui.label(body("Razer Ornata V3 (USB 1532:02A1): a 10-zone backlight keyboard with a 1x10 zone matrix. Lighting uses the extended-matrix command (class 0x0F: effect id 0x02, brightness id 0x04, read-back ids 0x82/0x84; varstore 1, LED 5, transaction 0x1F). On-board effects: Off, Static, Breathing, Spectrum and Wave. No per-key lighting, remap, macros, game mode, polling-rate or onboard-profile controls are offered for this model."));
                    ui.label(body("Every lighting write is read back from the keyboard. A write the keyboard does not apply is reported as not applied instead of being shown as done."));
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
