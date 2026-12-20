//! Cortex-style Performance section: read-only booster summary and per-device performance
//! controls gathered in one place. Nothing here closes processes or "cleans" the system.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{DeviceDetailTab, Page, SynapsisApp};

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    page_header(
        ui,
        "Performance",
        "Game Booster",
        "Cortex-style performance overview: real device DPI, polling and power settings in one place. Read-only process status; no process is closed.",
        |ui| {
            if secondary_button(ui, "Open Devices").clicked() {
                app.navigate(Page::Devices);
            }
        },
    );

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

    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("BOOSTER SUMMARY").size(11.5).strong().color(ACCENT));
            ui.add_space(2.0);
            ui.label(RichText::new(format!("{} device(s) ready for performance tuning", devices.len())).size(20.0).strong().color(TEXT));
            ui.label(body("Each detected Razer device keeps its DPI stages and polling rate in the active profile. Open a device to edit and push those settings; the full check set stays on Driver Lab."));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                badge(ui, "LIVE", ACCENT);
                badge(ui, if app.engine.synapse_running() { "SYNAPSE RUNNING" } else { "SYNAPSE CLOSED" }, MUTED);
                badge(ui, &match &game { Some(g) => format!("GAME: {g}"), None => "NO GAME DETECTED".into() }, if game.is_some() { AMBER } else { ACCENT });
            });
        });

    ui.add_space(12.0);

    ui.columns(2, |cols| {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(18))
            .show(&mut cols[0], |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("GAME BOOSTER · DEVICE SETTINGS").size(11.5).strong().color(ACCENT));
                ui.add_space(4.0);
                if devices.is_empty() {
                    ui.label(body("No Razer device detected. Connect a device and press Rescan HID on Devices."));
                }
                let mut open_key: Option<String> = None;
                for (key, name, pid, dpi, line) in &devices {
                    Frame::new()
                        .fill(Color32::from_rgb(21, 21, 21))
                        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(name).size(13.0).strong().color(TEXT));
                                    ui.label(RichText::new(format!("0x{pid:04X} · {dpi} DPI · {line}")).size(10.5).color(MUTED));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(18))
            .show(&mut cols[1], |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("CORTEX WORKFLOWS").size(11.5).strong().color(ACCENT));
                ui.add_space(4.0);
                ui.label(h3("Game Booster, System Clean, Speed Up, Defrag, My Rig"));
                ui.label(body("Cortex places these tools under the Booster app tab. Synapsis surfaces the real device performance controls and the live process snapshot; system cleanup, defrag and process termination are not implemented in this clean-room build, so no buttons pretend to run them."));
                ui.add_space(6.0);
                kv_row(ui, "Process watch", match &game { Some(g) => g.as_str(), None => "No linked game or fullscreen app detected" });
                kv_row(ui, "Synapse", if app.engine.synapse_running() { "Running" } else { "Closed" });
                kv_row(ui, "Windows audio endpoints", if app.data.settings.audio_guard { "Blocked by Audio Guard" } else { "Available on Kraken V4 Audio tab" });
                ui.add_space(8.0);
                if secondary_button(ui, "Open Driver Lab").clicked() {
                    app.navigate(Page::DriverLab);
                }
            });
    });

    ui.add_space(12.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("PERFORMANCE SETTINGS · HOW TO PUSH").size(11.5).strong().color(ACCENT));
            ui.label(body("Open a device from the sidebar or My Devices, choose the PERFORMANCE tab when the device has DPI or polling controls, then press Push performance. Kraken V4 headsets have no performance tab (the tab is hidden by the probe rule)."));
        });
}
