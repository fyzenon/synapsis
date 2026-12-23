//! Razer Synapse-style Dashboard: DEVICES cover card, MODULES tile grid, plus real
//! connection status and recent activity.

use eframe::egui::{self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::core::model::*;
use crate::core::quick_frame;
use crate::driver;

/// Small grey collapsible section header used by Razer for DEVICES / MODULES.
fn section_header(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
        ui.label(RichText::new("▾").size(10.0).color(muted_fg()));
        ui.label(RichText::new(text.to_ascii_uppercase()).size(11.0).strong().color(muted_fg()));
    });
}

/// Draw a small battery outline with a fill meter and the percent text. Real values only.
fn battery_mark(ui: &mut egui::Ui, pct: Option<u8>) {
    if let Some(p) = pct {
        ui.label(RichText::new(format!("{p}%")).size(11.5).strong().color(ink()));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 11.0), Sense::hover());
        let p = ui.painter();
        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, text_dim()), StrokeKind::Inside);
        p.rect_filled(
            egui::Rect::from_min_size(rect.min + Vec2::new(2.0, 2.0), Vec2::new((rect.width() - 4.0) * pct.unwrap_or(0) as f32 / 100.0, rect.height() - 4.0)),
            CornerRadius::same(1),
            if pct.unwrap_or(0) < 20 { red() } else { accent() },
        );
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(rect.right() - 1.0, rect.center().y - 2.0), Vec2::new(2.0, 4.0)), 1.0, text_dim());
    }
}

/// Green circle with a dark glyph, like the Razer module icons.
fn module_icon(ui: &mut egui::Ui, glyph: &str, diameter: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(diameter, diameter), Sense::hover());
    let c = rect.center();
    ui.painter().circle_filled(c, diameter * 0.5, accent());
    ui.painter().text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(diameter * 0.34), on_accent());
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut action: Option<Page> = None;
    let mut rescan = false;
    let mut open_key: Option<String> = None;

    // Page strip: DASHBOARD selected green pill, other Synapse pages plain grey labels.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        for (text, selected) in [("DASHBOARD", true), ("GAMER ROOM", false), ("DEVICES & MODULES", false), ("GLOBAL SHORTCUTS", false)] {
            let (fill, fg) = if selected { (accent(), on_accent()) } else { (Color32::TRANSPARENT, text_dim()) };
            ui.add_enabled(
                false,
                Button::new(RichText::new(text).size(11.5).strong().color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(14)
                    .min_size(egui::vec2(0.0, 28.0)),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if secondary_button(ui, "Rescan HID").clicked() {
                rescan = true;
            }
        });
    });
    ui.add_space(8.0);

    // Detected-now status line (real HID scan state only). Kept as a quiet inline line.
    let detected_pids: Vec<u16> = app
        .devices
        .iter()
        .filter(|d| d.origin == DeviceOrigin::Detected)
        .map(|d| d.spec.pid)
        .collect();
    let any_connected = !detected_pids.is_empty();
    let status_line = super::machine_status_line(&detected_pids, &app.dongle_link);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.label(RichText::new("DETECTED NOW").size(10.0).strong().color(accent()));
        ui.label(RichText::new(status_line.as_str()).size(11.5).color(if any_connected { text_dim() } else { amber() }));
    });
    ui.add_space(12.0);

    let profile = app.data.active_profile().clone();
    let devices = app.listed_devices();
    let guard_rows = driver::safety_summary(&app.engine, &app.data);
    let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
    let total_w = ui.available_width();
    let anim_time = app.anim_time;

    // ---------------------------------------------------------------- DEVICES
    section_header(ui, "DEVICES");
    ui.add_space(6.0);
    if devices.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(total_w - 40.0);
            ui.label(body("No Razer device found. Connect a Razer device with a USB data cable and press Rescan HID."));
        });
    } else {
        let card_gap = 16.0;
        let cols = ((total_w + card_gap) / (292.0 + card_gap)).floor().max(1.0) as usize;
        let card_w = ((total_w - card_gap * (cols as f32 - 1.0)) / cols as f32).min(292.0).max(180.0);
        let card_h = (card_w * 0.757).clamp(170.0, 221.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(card_gap, card_gap);
            for dev in devices.iter() {
                let spec = &dev.spec;
                let display_name = app.data.device_display_name(&dev.key, spec);
                let settings = app.data.settings_for_device_ref(&dev.key, spec);
                let pct = dev.battery.map(|(p, _)| p);
                let selected = app.selected_device.as_deref() == Some(dev.key.as_str());
                let frame = Frame::new()
                    .fill(surface())
                    .stroke(Stroke::new(if selected { 1.3_f32 } else { 1.0_f32 }, if selected { accent() } else { border() }))
                    .corner_radius(CornerRadius::same(soft_radius()))
                    .inner_margin(Margin::same(14));
                let inner = frame.show(ui, |ui| {
                    // The frame is created inside horizontal_wrapped, so its child inherits a
                    // horizontal layout. A vertical child gives the card its own column.
                    ui.vertical(|ui| {
                    ui.set_width(card_w - 28.0);
                    ui.set_height(card_h - 28.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(spec.pid_label()).size(10.0).color(muted_fg()).monospace());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            battery_mark(ui, pct);
                        });
                    });
                    ui.add_space(4.0);
                    let colors = quick_frame(spec, &settings.lighting.effect, settings.lighting.brightness, anim_time);
                    let mesh_size = Vec2::new((card_w - 80.0).clamp(80.0, 180.0), (card_h - 105.0).clamp(60.0, 116.0));
                    ui.vertical_centered(|ui| {
                        mesh_preview(ui, spec.layout, &colors, mesh_size);
                    });
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Label::new(RichText::new(display_name.to_ascii_uppercase()).size(12.5).strong().color(ink())).truncate());
                        ui.label(RichText::new(format!("Profile: {}", profile.name)).size(11.5).color(accent()));
                    });
                    });
                });
                let resp = ui.interact(inner.response.rect, ui.id().with(("dash-dev", &dev.key)), Sense::click());
                if resp.clicked() {
                    open_key = Some(dev.key.clone());
                }
            }
        });
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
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

    ui.add_space(16.0);

    // ---------------------------------------------------------------- MODULES
    section_header(ui, "MODULES");
    ui.add_space(6.0);
    let modules: [(&str, &str, String, Page); 8] = [
        ("M", "Macro", format!("{} macro(s) · record, preview and play keys", app.data.macros.len()), Page::Macros),
        ("G", "Linked Games", format!("{} linked game(s) · switch profiles by game", app.data.linked_games.len()), Page::Linked),
        ("E", "Chroma Effects", format!("{} quick effect preset(s)", EffectKind::all_quick().len()), Page::Effects),
        ("S", "Chroma Studio", format!("{} layer(s) · top layer wins", app.data.studio.layers.len()), Page::Studio),
        ("C", "Chroma Connect", "Chroma SDK status and what this build does not do".into(), Page::Connect),
        ("B", "Performance", "Cortex-style booster summary and real device settings".into(), Page::Performance),
        ("P", "Profiles", format!("{} profile(s) · export and backup", app.data.profiles.len()), Page::Profiles),
        ("L", "Driver Lab", "Protocol frames, HID scan and safety checks".into(), Page::DriverLab),
    ];
    let tile_gap = 16.0;
    let tile_cols = ((total_w + tile_gap) / (220.0 + tile_gap)).floor().clamp(2.0, 4.0) as usize;
    let tile_w = ((total_w - tile_gap * (tile_cols as f32 - 1.0)) / tile_cols as f32).floor();
    let tile_h = (tile_w * 0.757).clamp(132.0, 221.0);
    for row in modules.chunks(tile_cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(tile_gap, tile_gap);
            for (glyph, title, sub, page) in row {
                let frame = Frame::new()
                    .fill(surface())
                    .stroke(Stroke::new(1.0_f32, border()))
                    .corner_radius(CornerRadius::same(soft_radius()))
                    .inner_margin(Margin::same(12));
                let inner = frame.show(ui, |ui| {
                    ui.set_width(tile_w - 24.0);
                    ui.set_height(tile_h - 24.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space((tile_h * 0.10).clamp(4.0, 22.0));
                        module_icon(ui, glyph, (tile_h * 0.34).clamp(46.0, 76.0));
                        ui.add_space(10.0);
                        ui.add(egui::Label::new(RichText::new(title.to_ascii_uppercase()).size(11.5).strong().color(ink())).wrap());
                        ui.add(egui::Label::new(RichText::new(sub.as_str()).size(10.0).color(muted_fg())).wrap());
                    });
                });
                let resp = ui.interact(inner.response.rect, ui.id().with(("dash-mod", title)), Sense::click());
                if resp.clicked() {
                    action = Some(*page);
                }
            }
        });
        ui.add_space(tile_gap);
    }

    ui.add_space(4.0);

    // ------------------------------------------- CONNECTION + RECENT ACTIVITY
    let gap = 16.0;
    let col_w = ((total_w - gap) / 2.0).max(300.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                ui.horizontal(|ui| {
                    card_heading(ui, "CONNECTION");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge(ui, if live { "LIVE" } else { "OFFLINE" }, if live { accent() } else { amber() });
                    });
                });
                ui.label(note(ui, "Writes go to detected Razer hardware. Optional pause-in-games and audio HID blocks live in Settings."));
                ui.add_space(6.0);
                for (label_text, ok, text) in guard_rows.iter().take(6) {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, if *ok { accent() } else { amber() });
                        ui.label(RichText::new(label_text).size(11.5).strong().color(text_dim()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(text.as_str()).size(11.0).color(if *ok { muted_fg() } else { amber() })).truncate());
                        });
                    });
                }
                ui.add_space(4.0);
                if ghost_button(ui, "Open Driver Lab ->").clicked() {
                    action = Some(Page::DriverLab);
                }
            });
        });
        ui.vertical(|ui| {
            ui.set_width(col_w);
            card_frame().show(ui, |ui| {
                ui.set_width(col_w - 40.0);
                card_heading_row(ui, "RECENT ACTIVITY", "Last five log lines. The full log is on Driver Lab.");
                ui.add_space(4.0);
                let logs: Vec<_> = app.engine.logs.iter().rev().take(5).cloned().collect();
                if logs.is_empty() {
                    empty_state(ui, "No activity yet", "Commands and guard changes appear here.");
                }
                for log in logs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&log.elapsed).size(10.0).color(muted_fg()).monospace());
                        ui.label(RichText::new(log.level.tag()).size(9.5).strong().color(rgb_color(log.level.color())).monospace());
                        ui.add(egui::Label::new(RichText::new(log.text).size(11.0).color(text_dim())).truncate());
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
