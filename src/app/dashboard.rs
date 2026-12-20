//! Synapse-style Dashboard: device card first, then modules, plus real connection status.

use eframe::egui::{self, Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::core::model::*;
use crate::driver;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut action: Option<Page> = None;
    let mut rescan = false;
    let mut open_key: Option<String> = None;

    // Page strip: DASHBOARD selected green pill, other Synapse pages plain grey labels.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        for (text, selected) in [("DASHBOARD", true), ("GAMER ROOM", false), ("DEVICES & MODULES", false), ("GLOBAL SHORTCUTS", false)] {
            let (fill, fg) = if selected { (ACCENT, DARK_TEXT) } else { (Color32::TRANSPARENT, Color32::from_rgb(175, 175, 175)) };
            ui.add_enabled(
                false,
                Button::new(RichText::new(text).size(11.5).strong().color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(14)
                    .min_size(egui::vec2(if selected { 0.0 } else { 0.0 }, 28.0)),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, "Rescan HID").clicked() {
                rescan = true;
            }
        });
    });
    ui.add_space(10.0);

    // Detected-now status line (real HID scan state only).
    let detected_pids: Vec<u16> = app
        .devices
        .iter()
        .filter(|d| d.origin == DeviceOrigin::Detected)
        .map(|d| d.spec.pid)
        .collect();
    let any_connected = !detected_pids.is_empty();
    let status_line = super::machine_status_line(&detected_pids, &app.dongle_link);
    let strip_w = ui.available_width();
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, if any_connected { Color32::from_rgb(32, 32, 32) } else { AMBER }))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(14, 9))
        .show(ui, |ui| {
            ui.set_width(strip_w - 28.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                ui.label(RichText::new("DETECTED NOW").size(10.0).strong().color(ACCENT));
                ui.label(RichText::new(status_line.as_str()).size(12.0).strong().color(if any_connected { TEXT } else { AMBER }));
            });
        });
    ui.add_space(14.0);

    let profile = app.data.active_profile().clone();
    let devices = app.devices.clone();
    let guard_rows = driver::safety_summary(&app.engine, &app.data);
    let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
    let total_w = ui.available_width();
    let gap = 16.0;
    let left_w = ((total_w - gap) * 0.62).max(440.0);
    let right_w = (total_w - gap - left_w).max(280.0);

    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "DEVICES", "Devices detected by the read-only HID scan. Click a device to open its page.");
                ui.add_space(6.0);
                if devices.is_empty() {
                    ui.label(body("No Razer device found. Connect a Razer device with a USB data cable and press Rescan HID."));
                }
                for dev in devices.iter() {
                    let spec = &dev.spec;
                    let display_name = app.data.device_display_name(&dev.key, spec);
                    let settings = app.data.settings_for_device_ref(&dev.key, spec);
                    let pct = dev.battery.map(|(p, _)| p);
                    let accent = pct.map(|p| if p < 20 { RED } else { ACCENT }).unwrap_or(ACCENT);
                    let (resp, _) = selectable_card(ui, app.selected_device.as_deref() == Some(dev.key.as_str()), ("dash-dev", &dev.key), |ui| {
                        ui.horizontal(|ui| {
                            // Battery ring / percent (real value only; "—" when not read).
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(46.0, 46.0), Sense::hover());
                            let c = rect.center();
                            ui.painter().circle_stroke(c, 19.0, Stroke::new(2.5_f32, Color32::from_rgb(50, 50, 50)));
                            if let Some(p) = pct {
                                let frac = (p as f32 / 100.0).clamp(0.0, 1.0);
                                let mut prev = c + egui::vec2(0.0, -19.0);
                                let steps = 36;
                                for i in 1..=steps {
                                    let a = -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU * (i as f32 / steps as f32);
                                    let pt = c + egui::vec2(a.cos() * 19.0, a.sin() * 19.0);
                                    ui.painter().line_segment([prev, pt], Stroke::new(2.5_f32, accent));
                                    prev = pt;
                                }
                            }
                            ui.painter().text(c, egui::Align2::CENTER_CENTER, pct.map(|p| format!("{p}%")).unwrap_or_else(|| "?".into()), egui::FontId::proportional(11.0), TEXT);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(RichText::new(display_name.to_ascii_uppercase()).size(14.0).strong().color(TEXT)).truncate());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&profile.name).size(11.5).color(TEXT_DIM));
                                    ui.label(RichText::new(format!("· {} · {}% brightness", settings.lighting.effect.kind.label(), settings.lighting.brightness)).size(11.0).color(MUTED));
                                });
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                badge(ui, spec.pid_label().as_str(), MUTED);
                                if spec.category.is_audio() {
                                    badge(ui, "AUDIO DEVICE", CYAN);
                                }
                            });
                        });
                    });
                    if resp.clicked() {
                        open_key = Some(dev.key.clone());
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, "Open Devices").clicked() {
                        action = Some(Page::Devices);
                    }
                    if secondary_button(ui, "Device Catalog").clicked() {
                        app.devices_tab = super::DevicesTab::Catalog;
                        app.device_detail = false;
                        action = Some(Page::Devices);
                    }
                    if ghost_button(ui, &format!("Active profile: {} ->", profile.name)).clicked() {
                        action = Some(Page::Profiles);
                    }
                });
            });

            ui.add_space(14.0);

            // MODULES list, in the order Razer lists its Synapse modules.
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "MODULES", "Synapsis pages grouped like the Razer Synapse modules.");
                ui.add_space(4.0);
                let modules: [(&str, String, Page); 8] = [
                    ("Macro", format!("{} macro(s) · record, preview and play keys", app.data.macros.len()), Page::Macros),
                    ("Linked Games", format!("{} linked game(s) · switch profiles by game", app.data.linked_games.len()), Page::Linked),
                    ("Chroma Effects", format!("{} quick effect preset(s)", EffectKind::all_quick().len()), Page::Effects),
                    ("Chroma Studio", format!("{} layer(s) · top layer wins", app.data.studio.layers.len()), Page::Studio),
                    ("Chroma Connect", "Chroma SDK status and what this build does not do".into(), Page::Connect),
                    ("Performance", "Cortex-style booster summary and real device settings".into(), Page::Performance),
                    ("Profiles", format!("{} profile(s) · export and backup", app.data.profiles.len()), Page::Profiles),
                    ("Driver Lab", "Protocol frames, HID scan and safety checks".into(), Page::DriverLab),
                ];
                for (title, sub, page) in modules {
                    Frame::new()
                        .fill(Color32::from_rgb(20, 20, 20))
                        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 10.0, Color32::from_rgb(38, 38, 38));
                                ui.painter().circle_stroke(dot.center(), 4.0, Stroke::new(1.5_f32, ACCENT));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(title).size(12.5).strong().color(TEXT));
                                    ui.label(RichText::new(sub).size(11.0).color(MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ghost_button(ui, "Open  ›").clicked() {
                                        action = Some(page);
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });
        });

        ui.add_space(gap);

        ui.vertical(|ui| {
            ui.set_width(right_w);
            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                ui.horizontal(|ui| {
                    card_heading(ui, "CONNECTION");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge(ui, if live { "LIVE" } else { "OFFLINE" }, if live { ACCENT } else { AMBER });
                    });
                });
                ui.label(note(ui, "Writes go to detected Razer hardware. Optional pause-in-games and audio HID blocks live in Settings."));
                ui.add_space(6.0);
                for (label_text, ok, text) in guard_rows.iter().take(6) {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, if *ok { ACCENT } else { AMBER });
                        ui.label(RichText::new(label_text).size(11.5).strong().color(TEXT_DIM));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(text.as_str()).size(11.0).color(if *ok { MUTED } else { AMBER })).truncate());
                        });
                    });
                }
                ui.add_space(4.0);
                if ghost_button(ui, "Open Driver Lab ->").clicked() {
                    action = Some(Page::DriverLab);
                }
            });

            ui.add_space(14.0);

            card_frame().show(ui, |ui| {
                ui.set_width(right_w - 40.0);
                card_heading_row(ui, "RECENT ACTIVITY", "Last five log lines. The full log is on Driver Lab.");
                ui.add_space(4.0);
                let logs: Vec<_> = app.engine.logs.iter().rev().take(5).cloned().collect();
                if logs.is_empty() {
                    empty_state(ui, "No activity yet", "Commands and guard changes appear here.");
                }
                for log in logs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&log.elapsed).size(10.0).color(MUTED).monospace());
                        ui.label(RichText::new(log.level.tag()).size(9.5).strong().color(rgb_color(log.level.color())).monospace());
                        ui.add(egui::Label::new(RichText::new(log.text).size(11.0).color(TEXT_DIM)).truncate());
                    });
                }
                ui.add_space(4.0);
                if ghost_button(ui, "Open Driver Lab log ->").clicked() {
                    action = Some(Page::DriverLab);
                }
            });
        });
    });

    if rescan {
        app.rescan();
    }
    if let Some(key) = open_key {
        app.open_device(&key);
    }
    if let Some(page) = action {
        app.navigate(page);
    }
}

#[allow(dead_code)]
fn _unused() -> egui::Vec2 {
    egui::vec2(0.0, 0.0)
}
