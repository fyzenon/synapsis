//! Cortex-style Performance section: read-only booster summary and per-device performance
//! controls gathered in one place. Nothing here closes processes or "cleans" the system.

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, Page, SynapsisApp};

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    // Cortex second-bar style strip: GAME BOOSTER is selected, the other labels are page chrome
    // for tools this clean-room build does not implement (no dead buttons).
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        for (label_text, selected) in [
            ("GAME BOOSTER", true),
            ("SYSTEM CLEAN", false),
            ("SPEED UP", false),
            ("DEFRAG", false),
            ("MY RIG", false),
        ] {
            if selected {
                ui.add(
                    egui::Button::new(RichText::new(label_text).size(11.5).strong().color(DARK_TEXT))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(14)
                        .min_size(egui::vec2(0.0, 28.0)),
                );
            } else {
                ui.add(
                    egui::Button::new(RichText::new(label_text).size(11.5).color(Color32::from_rgb(175, 175, 175)))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(14)
                        .min_size(egui::vec2(0.0, 28.0)),
                );
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, "Open Devices").clicked() {
                app.navigate(Page::Devices);
            }
        });
    });
    ui.add_space(8.0);

    let game = app.engine.game_running().map(|s| s.to_string());
    let devices: Vec<(String, String, u16, u32, String)> = app
        .devices
        .iter()
        .map(|d| {
            let s = app.data.settings_for_device_ref(&d.key, &d.spec);
            let dpi = s.performance.dpi_stages.get(s.performance.active_dpi_stage).copied().unwrap_or(1600);
            (
                d.key.clone(),
                app.data.device_display_name(&d.key, &d.spec),
                d.spec.pid,
                dpi,
                format!("{} Hz polling · {} stage(s)", s.performance.polling_rate, s.performance.dpi_stages.len()),
            )
        })
        .collect();

    // --- Summary block (Cortex Booster layout: large status line, then buttons/badges) --------
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 32)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let status_line = if devices.is_empty() {
                "No Razer device detected yet".to_string()
            } else if devices.len() == 1 {
                "1 device ready for performance tuning".to_string()
            } else {
                format!("{} devices ready for performance tuning", devices.len())
            };
            ui.label(RichText::new(status_line).size(21.0).strong().color(TEXT));
            ui.add_space(2.0);
            ui.label(body(
                "Cortex-style performance overview: real device DPI, polling and power settings in one place. Read-only process status; no process is closed.",
            ));
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                badge(ui, "LIVE", ACCENT);
                badge(ui, if app.engine.synapse_running() { "SYNAPSE RUNNING" } else { "SYNAPSE CLOSED" }, MUTED);
                badge(ui, &match &game { Some(g) => format!("GAME: {g}"), None => "NO GAME DETECTED".into() }, if game.is_some() { AMBER } else { ACCENT });
            });
        });

    ui.add_space(12.0);

    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DEVICE PERFORMANCE SETTINGS", "Each detected Razer device keeps its DPI stages and polling rate in the active profile. Open a device to edit and push those settings.");
            ui.add_space(6.0);
            if devices.is_empty() {
                ui.label(body("No Razer device detected. Connect a device and press Rescan HID on Devices."));
            }
            let mut open_key: Option<String> = None;
            for (key, name, pid, dpi, line) in &devices {
                Frame::new()
                    .fill(Color32::from_rgb(21, 21, 21))
                    .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(name).size(13.0).strong().color(TEXT));
                                ui.label(RichText::new(format!("0x{pid:04X} · {dpi} DPI · {line}")).size(10.5).color(MUTED));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, "Open performance tab").clicked() {
                                    open_key = Some(key.clone());
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
            if let Some(key) = open_key {
                app.selected_device = Some(key);
                app.device_detail = true;
                app.device_tab = DeviceDetailTab::Performance;
                app.navigate(Page::Devices);
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "CORTEX WORKFLOWS", "Cortex places these tools under the Booster app tab. Synapsis surfaces the real device performance controls and the live process snapshot; system cleanup, defrag and process termination are not implemented in this clean-room build, so no buttons pretend to run them.");
            ui.add_space(6.0);
            ui.label(h3("Game Booster, System Clean, Speed Up, Defrag, My Rig"));
            ui.label(body(
                "Cortex places these tools under the Booster app tab. Synapsis surfaces the real device performance controls and the live process snapshot; system cleanup, defrag and process termination are not implemented in this clean-room build, so no buttons pretend to run them.",
            ));
            ui.add_space(8.0);
            kv_row(ui, "Process watch", match &game { Some(g) => g.as_str(), None => "No linked game or fullscreen app detected" });
            kv_row(ui, "Synapse", if app.engine.synapse_running() { "Running" } else { "Closed" });
            kv_row(ui, "Windows audio endpoints", if app.data.settings.audio_guard { "Blocked by Audio Guard" } else { "Available on Kraken V4 Audio tab" });
            ui.add_space(10.0);
            if secondary_button(ui, "Open Driver Lab").clicked() {
                app.navigate(Page::DriverLab);
            }
        });
    });

    ui.add_space(12.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "PERFORMANCE SETTINGS · HOW TO PUSH", "Open a device from the sidebar or My Devices, choose the PERFORMANCE tab when the device has DPI or polling controls, then press Push performance. Kraken V4 headsets have no performance tab (the tab is hidden by the probe rule).");
        ui.add_space(4.0);
        ui.label(body(
            "Open a device from the sidebar or My Devices, choose the PERFORMANCE tab when the device has DPI or polling controls, then press Push performance. Kraken V4 headsets have no performance tab (the tab is hidden by the probe rule).",
        ));
    });
}
