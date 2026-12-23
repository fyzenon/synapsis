//! Chroma Studio: layer stack, per-LED masks, Select / Pen / Bucket tools and canvas.

use eframe::egui::{self, Align, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{StudioTool, SynapsisApp};
use crate::core::lighting::studio_frame;
use crate::driver::LogLevel;
use crate::core::model::*;
use crate::core::state::new_id;

const BRUSH_COLORS: [Rgb; 8] = [
    [255, 92, 108],
    [255, 184, 77],
    [255, 232, 110],
    [68, 240, 138],
    [45, 212, 239],
    [88, 130, 255],
    [162, 104, 255],
    [255, 86, 196],
];

/// Chroma Studio strip: left effect name, centre green pill CHROMA STUDIO, right help mark.
fn studio_strip(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("1. Chroma Effect 1").size(11.5).color(TEXT_DIM));
        let avail = ui.available_width();
        ui.add_space((avail * 0.5 - 90.0).max(10.0));
        ui.add(
            egui::Button::new(RichText::new("CHROMA STUDIO").size(11.5).strong().color(DARK_TEXT))
                .fill(ACCENT)
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(130.0, 28.0)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            help_dot(ui, "Stack effects, mask LEDs per layer and paint on the canvas. The top layer wins.");
        });
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER_SOFT);
    ui.add_space(8.0);
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let targets = app.lighting_devices();
    if targets.is_empty() {
        studio_strip(ui);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "Chroma studio", "Stack effects, mask LEDs per layer and paint on the canvas.");
            empty_state(
                ui,
                "No Razer lighting device found",
                "Connect a Razer lighting device and press Rescan HID.",
            );
        });
        return;
    }
    if !targets.iter().any(|d| d.key == app.studio_target) {
        app.studio_target = targets[0].key.clone();
    }

    let mut push_clicked = false;
    let mut clear_paint = false;
    let mut add_kind: Option<EffectKind> = None;
    let studio_push_reason = app
        .device(&app.studio_target)
        .cloned()
        .and_then(|d| app.studio_push_disable_reason(&d.key, &d.spec));
    let push_blocked = studio_push_reason.is_some();
    let push_reason_text = studio_push_reason.clone().unwrap_or_default();

    studio_strip(ui);
    ui.horizontal(|ui| {
        let names: Vec<(String, String)> = targets.iter().map(|d| (d.key.clone(), app.data.device_display_name(&d.key, &d.spec))).collect();
        let sel_name = names.iter().find(|(k, _)| *k == app.studio_target).map(|(_, n)| n.clone()).unwrap_or_default();
        let mut sel = app.studio_target.clone();
        ComboBox::from_id_salt("studio_target").selected_text(sel_name).width(210.0).show_ui(ui, |ui| {
            for (key, name) in &names {
                ui.selectable_value(&mut sel, key.clone(), name);
            }
        });
        if sel != app.studio_target {
            app.studio_target = sel;
        }
        ui.label(RichText::new("DEVICE").size(10.0).strong().color(MUTED));
        let _ = (push_clicked, push_blocked, push_reason_text);
    });
    ui.add_space(6.0);
    if let Some(reason) = &studio_push_reason {
        ui.label(RichText::new(format!("Studio frame auto-send is off: {reason}")).size(11.5).color(AMBER));
        ui.add_space(4.0);
    } else {
        ui.label(note(ui, "The composite frame follows your edits and is sent to the selected device automatically, at most once every 220 ms."));
        ui.add_space(4.0);
    }

    // --- Toolbar -----------------------------------------------------------
    card_frame()
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.label(label("TOOLS"));
                let old_tool = app.studio_tool;
                let mut tool = app.studio_tool;
                if choice_chips(ui, &mut tool, &[
                    (StudioTool::Select, "Select"),
                    (StudioTool::Pen, "Pen"),
                    (StudioTool::Eraser, "Eraser"),
                    (StudioTool::Bucket, "Bucket"),
                    (StudioTool::Line, "Line"),
                    (StudioTool::Rect, "Rect"),
                ]) {
                    app.studio_tool = tool;
                }
                if tool != old_tool {
                    app.studio_tool = tool;
                    // A half-finished Line/Rect start must not carry over to the next tool.
                    app.studio_shape_start = None;
                }
                ui.label(RichText::new("|").size(13.0).color(BORDER));
                ui.label(label("BRUSH"));
                for sw in BRUSH_COLORS {
                    let selected = app.studio_brush == sw;
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
                    ui.painter().rect_filled(rect, CornerRadius::same(6), rgb_color(sw));
                    if selected {
                        ui.painter().rect_stroke(rect.expand(1.5), CornerRadius::same(7), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Outside);
                    }
                    if resp.clicked() {
                        app.studio_brush = sw;
                    }
                }
                ui.color_edit_button_srgb(&mut app.studio_brush);
                ui.label(RichText::new("|").size(13.0).color(BORDER));
                let mut show_mask = app.studio_show_mask;
                if razer_toggle(ui, &mut show_mask, "Mask dim") {
                    app.studio_show_mask = show_mask;
                }
                if secondary_button(ui, "Clear paint").clicked() {
                    clear_paint = true;
                }
            });
            ui.add_space(4.0);
            ui.label(note(ui, app.studio_tool.hint()));
        });

    ui.add_space(8.0);
    // LED zones of the canvas for the selected device: saved effects store strokes at this length.
    let save_zones = app.device(&app.studio_target).map(|d| d.spec.mesh_zones()).unwrap_or(9).clamp(1, 15);
    // Playback range and saved effects (Round 19).
    card_frame()
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.label(label("PLAYBACK"));
                ui.label(body("Start (s)"));
                let mut s = app.data.studio.playback_start;
                if ui.add(egui::DragValue::new(&mut s).range(0.0..=120.0).speed(0.1).fixed_decimals(1)).changed() {
                    app.data.studio.playback_start = s.clamp(0.0, 119.0);
                    if app.data.studio.playback_end <= app.data.studio.playback_start + 0.1 {
                        app.data.studio.playback_end = app.data.studio.playback_start + 0.1;
                    }
                    app.dirty();
                }
                ui.label(body("End (s)"));
                let mut e = app.data.studio.playback_end;
                if ui.add(egui::DragValue::new(&mut e).range(0.1..=120.0).speed(0.1).fixed_decimals(1)).changed() {
                    app.data.studio.playback_end = e.clamp(app.data.studio.playback_start + 0.1, 120.0);
                    app.dirty();
                }
                ui.label(note(ui, "The preview loops between start and end. Push sends the frame at the current loop time."));
                ui.label(RichText::new("|").size(13.0).color(BORDER));
                ui.label(label("SAVE EFFECT"));
                if ui.add(egui::TextEdit::singleline(&mut app.studio_save_name).desired_width(170.0).hint_text("Effect name")).changed() {
                    // typed
                }
                if secondary_button(ui, "Save effect").clicked() {
                    let name = app.studio_save_name.trim().to_string();
                    if name.is_empty() {
                        app.err("Type an effect name first.");
                    } else {
                        let replaced = app.data.studio.saved.iter().any(|x| x.name.eq_ignore_ascii_case(&name));
                        let scene = SavedScene::capture(new_id("scene"), name.clone(), &app.data.studio, save_zones);
                        let painted = scene.painted_count();
                        app.data.studio.saved.retain(|x| !x.name.eq_ignore_ascii_case(&name));
                        app.data.studio.saved.push(scene);
                        app.data.studio.saved.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                        app.studio_save_name.clear();
                        app.dirty();
                        app.engine.log(
                            LogLevel::Info,
                            format!(
                                "Studio effect {}: {name} ({} layers, {painted} painted LEDs of {save_zones} zones, {} saved)",
                                if replaced { "replaced" } else { "saved" },
                                app.data.studio.layers.len(),
                                app.data.studio.saved.len()
                            ),
                        );
                        app.ok(format!("Effect {}: {name} ({painted} painted LEDs)", if replaced { "replaced" } else { "saved" }));
                    }
                }
            });
            if !app.data.studio.saved.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(label("SAVED EFFECTS"));
                    let saved = app.data.studio.saved.clone();
                    let mut load: Option<SavedScene> = None;
                    let mut del: Option<String> = None;
                    for sc in &saved {
                        ui.horizontal(|ui| {
                            if secondary_button(ui, &format!("{} · {} painted", sc.name, sc.painted_count())).clicked() {
                                load = Some(sc.clone());
                            }
                            if danger_button(ui, "Delete").clicked() {
                                del = Some(sc.id.clone());
                            }
                        });
                    }
                    if let Some(sc) = load {
                        let name = sc.name.clone();
                        let painted = sc.painted_count();
                        sc.apply_to(&mut app.data.studio, save_zones);
                        app.studio_selected_layer = app.data.studio.layers.first().map(|l| l.id.clone());
                        app.studio_shape_start = None;
                        app.dirty();
                        app.engine.log(LogLevel::Info, format!("Studio effect loaded: {name} ({painted} painted LEDs of {save_zones} zones)"));
                        app.ok(format!("Loaded effect: {name} ({painted} painted LEDs)"));
                    }
                    if let Some(id) = del {
                        app.data.studio.saved.retain(|x| x.id != id);
                        app.dirty();
                    }
                });
            }
            let clock = app.data.studio.loop_time(app.anim_time);
            ui.label(note(ui, &format!("Loop time now {:.1} s (range {:.1} .. {:.1} s). Frames pushed from this page: {}.", clock, app.data.studio.playback_start, app.data.studio.playback_end, app.studio_frames_pushed)));
        });

    ui.add_space(8.0);
    if clear_paint {
        app.data.studio.clear_paint();
        app.dirty();
        app.info("Paint strokes cleared. Layer stack kept.");
    }
    if let Some(kind) = add_kind {
        let n = app.data.studio.layers.len() + 1;
        let name = format!("{} {n}", kind.label());
        let layer = EffectLayer::new(new_id("layer"), name, EffectSpec::preset(kind));
        let id = layer.id.clone();
        app.data.studio.layers.insert(0, layer);
        app.studio_selected_layer = Some(id);
        app.dirty();
    }

    let Some(dev) = app.device(&app.studio_target).cloned() else { return };
    let spec = dev.spec.clone();
    let display_name = app.data.device_display_name(&dev.key, &spec);
    let zones = spec.mesh_zones();
    let time = app.data.studio.loop_time(app.anim_time);
    let studio_snapshot = app.data.studio.clone();
    let colors = studio_frame(&studio_snapshot, &spec, time);

    if app.studio_selected_layer.as_ref().map(|id| !app.data.studio.layers.iter().any(|l| l.id == *id)).unwrap_or(true) {
        app.studio_selected_layer = app.data.studio.layers.first().map(|l| l.id.clone());
    }
    let sel_idx = app
        .studio_selected_layer
        .as_ref()
        .and_then(|id| app.data.studio.layers.iter().position(|l| l.id == *id));
    let active_layer = sel_idx.and_then(|i| app.data.studio.layers.get(i)).cloned();

    let total_w = ui.available_width();
    let left_w = (total_w * 0.22).clamp(240.0, 300.0);
    let right_w = (total_w * 0.24).clamp(270.0, 330.0);
    let center_w = (total_w - left_w - right_w - 28.0).max(360.0);

    ui.horizontal_top(|ui| {
        // --- Layers + properties column --------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let mut select_layer: Option<String> = None;
            let mut toggle_layer: Option<(usize, bool)> = None;
            let mut move_layer: Option<(usize, isize)> = None;
            let layers = app.data.studio.layers.clone();

            card_frame()
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(left_w - 28.0);
                    card_heading_row(ui, "Effect layers", "Layers render top to bottom. The top layer wins.");
                    ui.add_space(2.0);
                    if layers.is_empty() {
                        empty_state(ui, "No layers", "Add a layer to start stacking effects.");
                    }
                    for (i, layer) in layers.iter().enumerate() {
                        let selected = sel_idx == Some(i);
                        let frame = Frame::new()
                            .fill(if selected { Color32::from_rgb(17, 34, 34) } else { Color32::from_rgb(12, 18, 28) })
                            .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { BORDER_SOFT }))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(8));
                        frame.show(ui, |ui| {
                            ui.set_width(left_w - 44.0);
                            ui.horizontal(|ui| {
                                let mut en = layer.enabled;
                                if toggle_chip(ui, &mut en, "ON", "OFF") {
                                    toggle_layer = Some((i, en));
                                }
                                ui.vertical(|ui| {
                                    let name_resp = ui.add(
                                        egui::Button::new(RichText::new(&layer.name).size(12.5).strong().color(if selected { TEXT } else { TEXT_DIM }))
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(4),
                                    );
                                    if name_resp.clicked() && !selected {
                                        select_layer = Some(layer.id.clone());
                                    }
                                    let mask_count = layer.active_mask_count(zones);
                                    let mask_note = if layer.mask.is_empty() { format!("all {zones} LEDs") } else { format!("{mask_count}/{zones} LEDs") };
                                    ui.label(RichText::new(format!("{} · {mask_note}{}", layer.effect.kind.label(), if layer.locked { " · locked" } else { "" })).size(10.5).color(MUTED));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if i + 1 < layers.len() && ui.add(egui::Button::new(RichText::new("Dn").size(12.0).color(TEXT_DIM)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Move down").clicked() {
                                        move_layer = Some((i, 1));
                                    }
                                    if i > 0 && ui.add(egui::Button::new(RichText::new("Up").size(12.0).color(TEXT_DIM)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Move up").clicked() {
                                        move_layer = Some((i, -1));
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });

            ui.add_space(8.0);
            card_frame()
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(left_w - 28.0);
                    card_heading(ui, "Add effect");
                    ui.add_space(4.0);
                    let gap = 6.0;
                    let per_row = 3usize;
                    let cell_w = ((left_w - 28.0 - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
                    let kinds = EffectKind::all_studio();
                    for row in kinds.chunks(per_row) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                            for kind in row {
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell_w, 64.0), Sense::click());
                                let painter = ui.painter();
                                let bg = if resp.hovered() { Color32::from_rgb(26, 26, 26) } else { Color32::from_rgb(16, 16, 16) };
                                painter.rect_filled(rect, CornerRadius::same(6), bg);
                                painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, if resp.hovered() { BORDER } else { Color32::from_rgb(30, 30, 30) }), egui::StrokeKind::Inside);
                                let c = egui::pos2(rect.center().x, rect.top() + 22.0);
                                painter.circle_filled(c, 14.0, Color32::from_rgb(8, 8, 8));
                                let fx = EffectSpec::preset(*kind);
                                let colors: Vec<Rgb> = (0..8).map(|z| crate::core::lighting::render_effect(&fx, z, 8, time)).collect();
                                let ring = colors.iter().find(|cr| cr[0] + cr[1] + cr[2] > 30).copied().unwrap_or([68, 214, 44]);
                                painter.circle_stroke(c, 14.0, Stroke::new(2.0_f32, rgb_color(ring)));
                                let label = kind.label().to_ascii_uppercase();
                                let maxc = (((cell_w - 6.0) / 5.4).floor() as usize).max(6);
                                let short: String = if label.chars().count() > maxc { label.chars().take(maxc - 1).collect::<String>() + "…" } else { label };
                                painter.text(egui::pos2(rect.center().x, rect.top() + 48.0), Align2::CENTER_CENTER, short, FontId::proportional(8.5), Color32::from_rgb(170, 170, 170));
                                if resp.on_hover_text(format!("Add {} layer", kind.label())).clicked() {
                                    add_kind = Some(*kind);
                                }
                            }
                        });
                        ui.add_space(2.0);
                    }
                });

            // Apply layer-list actions
            if let Some((i, en)) = toggle_layer {
                if let Some(l) = app.data.studio.layers.get_mut(i) {
                    l.enabled = en;
                }
                app.dirty();
            }
            if let Some(id) = select_layer {
                app.studio_selected_layer = Some(id);
            }
            if let Some((i, dir)) = move_layer {
                let j = (i as isize + dir).clamp(0, app.data.studio.layers.len() as isize - 1) as usize;
                if i != j {
                    app.data.studio.layers.swap(i, j);
                    app.dirty();
                }
            }

        });

        ui.add_space(14.0);

        // --- Canvas ------------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(center_w);
            let canvas_h = match spec.layout {
                LayoutKind::Keyboard => 290.0,
                LayoutKind::Mouse => 230.0,
                LayoutKind::Mousepad => 300.0,
                LayoutKind::HeadsetRing => 310.0,
                _ => 280.0,
            };
            let mut layer_toggled: Option<usize> = None;
            Frame::new()
                .fill(Color32::from_rgb(11, 17, 27))
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(center_w - 32.0);
                    ui.horizontal(|ui| {
                        card_heading(ui, "Canvas");
                        badge(ui, spec.category.tag(), CYAN);
                        ui.add(egui::Label::new(RichText::new(&display_name).size(12.5).color(TEXT_DIM)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(l) = &active_layer {
                                ui.label(RichText::new(format!("Layer: {}", l.name)).size(11.5).color(ACCENT));
                            }
                        });
                    });
                    ui.label(note(ui, &format!("{} LED zones · {} x {} canvas grid", zones, mesh_dims(spec.layout).0, mesh_dims(spec.layout).1)));
                    ui.add_space(6.0);

                    let (canvas_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), canvas_h), Sense::hover());
                    let painter = ui.painter_at(canvas_rect);
                    painter.rect_filled(canvas_rect, CornerRadius::same(6), Color32::from_rgb(12, 12, 12));
                    let mut dy = canvas_rect.top() + 8.0;
                    while dy < canvas_rect.bottom() {
                        let mut dx = canvas_rect.left() + 8.0;
                        while dx < canvas_rect.right() {
                            painter.circle_filled(egui::pos2(dx, dy), 0.8, Color32::from_rgb(34, 34, 34));
                            dx += 16.0;
                        }
                        dy += 16.0;
                    }
                    painter.rect_stroke(canvas_rect, CornerRadius::same(6), Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 32)), egui::StrokeKind::Inside);

                    let area = canvas_rect.shrink(22.0);
                    let cells = mesh_cells(area, spec.layout);
                    let dims = mesh_dims(spec.layout);
                    let grid_cols = dims.0.max(1);
                    let primary_down = ui.input(|i| i.pointer.primary_down());
                    let secondary_down = ui.input(|i| i.pointer.secondary_down());
                    let tool = app.studio_tool;

                    for (zone, cell) in cells.iter().take(zones) {
                        let color = colors.get(*zone).copied().unwrap_or([8, 12, 18]);
                        let mask_off = app.studio_show_mask
                            && tool == StudioTool::Select
                            && active_layer.as_ref().map(|l| !l.applies_to(*zone)).unwrap_or(false);
                        paint_led_tile(&painter, *cell, color, spec.layout, mask_off, false);
                        let resp = ui.interact(*cell, egui::Id::new(("studio_cell", &app.studio_target, *zone)), Sense::click_and_drag());
                        if resp.hovered() {
                            painter.rect_stroke(*cell, CornerRadius::same(6), Stroke::new(1.6_f32, Color32::WHITE), egui::StrokeKind::Inside);
                        }
                        match tool {
                            StudioTool::Select => {
                                if resp.clicked() {
                                    if let Some(idx) = sel_idx {
                                        if let Some(layer) = app.data.studio.layers.get_mut(idx) {
                                            if layer.locked {
                                                // Locked layers keep their mask; report the reason below instead of a silent click.
                                                layer_toggled = Some(*zone);
                                            } else {
                                                let new_val = !layer.applies_to(*zone);
                                                layer.set_zone(*zone, zones, new_val);
                                                layer_toggled = Some(*zone);
                                            }
                                        }
                                    }
                                }
                            }
                            StudioTool::Pen => {
                                let paint = &mut app.data.studio.paint;
                                if paint.len() < zones {
                                    paint.resize(zones, None);
                                }
                                if resp.hovered() && secondary_down {
                                    paint[*zone] = None;
                                    layer_toggled = Some(*zone);
                                } else if resp.hovered() && (primary_down || resp.clicked()) {
                                    paint[*zone] = Some(app.studio_brush);
                                    layer_toggled = Some(*zone);
                                }
                            }
                            StudioTool::Eraser => {
                                if resp.hovered() && (primary_down || secondary_down || resp.clicked()) {
                                    let paint = &mut app.data.studio.paint;
                                    if paint.len() < zones {
                                        paint.resize(zones, None);
                                    }
                                    paint[*zone] = None;
                                    layer_toggled = Some(*zone);
                                }
                            }
                            StudioTool::Bucket => {
                                if resp.clicked() {
                                    let paint = &mut app.data.studio.paint;
                                    paint.clear();
                                    paint.resize(zones, Some(app.studio_brush));
                                    layer_toggled = Some(*zone);
                                } else if resp.secondary_clicked() {
                                    app.data.studio.paint.clear();
                                    layer_toggled = Some(*zone);
                                }
                            }
                            StudioTool::Line | StudioTool::Rect => {
                                if resp.clicked() {
                                    if let Some(a) = app.studio_shape_start {
                                        if a < zones && *zone < zones {
                                            let (r1, c1) = (a / grid_cols, a % grid_cols);
                                            let (r2, c2) = (*zone / grid_cols, *zone % grid_cols);
                                            let brush = app.studio_brush;
                                            let paint = &mut app.data.studio.paint;
                                            if paint.len() < zones {
                                                paint.resize(zones, None);
                                            }
                                            if tool == StudioTool::Rect {
                                                for rr in r1.min(r2)..=r1.max(r2) {
                                                    for cc in c1.min(c2)..=c1.max(c2) {
                                                        let idx = rr * grid_cols + cc;
                                                        if idx < zones {
                                                            paint[idx] = Some(brush);
                                                        }
                                                    }
                                                }
                                            } else {
                                                let (r1i, c1i, r2i, c2i) = (r1 as i32, c1 as i32, r2 as i32, c2 as i32);
                                                let steps = (r2i - r1i).abs().max((c2i - c1i).abs()).max(1);
                                                for i in 0..=steps {
                                                    let rr = (r1i + (r2i - r1i) * i / steps).max(0) as usize;
                                                    let cc = (c1i + (c2i - c1i) * i / steps).max(0) as usize;
                                                    let idx = rr * grid_cols + cc;
                                                    if idx < zones {
                                                        paint[idx] = Some(brush);
                                                    }
                                                }
                                            }
                                            app.studio_shape_start = None;
                                            layer_toggled = Some(*zone);
                                        }
                                    } else {
                                        app.studio_shape_start = Some(*zone);
                                    }
                                }
                            }
                        }
                    }
                    if tool == StudioTool::Select && sel_idx.is_none() {
                        ui.label(note(ui, "Add a layer to use Select, or switch to Pen/Bucket to paint."));
                    }
                    if matches!(tool, StudioTool::Line | StudioTool::Rect) {
                        ui.label(note(ui, if app.studio_shape_start.is_some() { "Shape: click the end LED." } else { "Shape: click the start LED." }));
                    }
                });
            if let Some(_zone) = layer_toggled {
                if let Some(idx) = sel_idx {
                    if app.data.studio.layers.get(idx).map(|l| l.locked).unwrap_or(false) && app.studio_tool == StudioTool::Select {
                        app.err("Layer mask is locked. Unlock it in Layer properties.");
                    }
                }
                app.dirty();
            }

            ui.add_space(8.0);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(center_w - 24.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("HOW IT WORKS").size(10.0).strong().color(MUTED).monospace());
                        ui.label(note(ui, "Layers render top to bottom. Select toggles an LED in the active layer mask; Pen paints per-LED colour on top of every layer; Bucket fills the whole canvas; right-click erases. Push sends the composite as custom frames to the selected device: the Kraken V4 base and dongle accept them, keyboards and mice are skipped with the reason on screen."));
                    });
                });
        });
        ui.add_space(14.0);
        // --- Inspector ---------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.add_space(8.0);

            // Properties of the selected layer
            if let Some(idx) = sel_idx {
                let mut layer = app.data.studio.layers[idx].clone();
                let mut ch = false;
                let mut delete = false;
                let mut fill_all = false;
                let mut fill_none = false;
                let mut fill_invert = false;
                card_frame()
                    .show(ui, |ui| {
                        ui.set_width(right_w - 40.0);
                        card_heading(ui, "Properties");
                        ui.add_space(4.0);
                        ui.label(label("LAYER NAME"));
                        if ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width(f32::INFINITY)).changed() {
                            ch = true;
                        }
                        ui.add_space(2.0);
                        ui.label(label("EFFECT"));
                        let old_kind = layer.effect.kind;
                        let mut kind = old_kind;
                        ComboBox::from_id_salt("studio_layer_kind").selected_text(kind.label()).width(ui.available_width()).show_ui(ui, |ui| {
                            for k in EffectKind::all_studio() {
                                ui.selectable_value(&mut kind, k, k.label());
                            }
                        });
                        if kind != old_kind {
                            layer.effect = EffectSpec::preset(kind);
                            ch = true;
                        }
                        // Colour pickers follow what the renderer reads for each effect: no
                        // picker for effects that ignore colour, one for effects that read only
                        // colour 1, two for Ripple/Fire/Gradient/Sweep/Morph, and an optional
                        // second colour for Breathing/Reactive/Starlight when Two colours is on.
                        let fx_kind = layer.effect.kind;
                        let uses_colour1 = matches!(
                            fx_kind,
                            EffectKind::Static
                                | EffectKind::Breathing
                                | EffectKind::Reactive
                                | EffectKind::Starlight
                                | EffectKind::Ripple
                                | EffectKind::Fire
                                | EffectKind::Gradient
                                | EffectKind::Sweep
                                | EffectKind::Morph
                        );
                        let uses_two = matches!(
                            fx_kind,
                            EffectKind::Ripple | EffectKind::Fire | EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph
                        );
                        let optional_two = matches!(
                            fx_kind,
                            EffectKind::Breathing | EffectKind::Reactive | EffectKind::Starlight
                        );
                        if uses_colour1 {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(label("COLOUR 1"));
                                if ui.color_edit_button_srgb(&mut layer.effect.params.color1).changed() {
                                    ch = true;
                                }
                                if uses_two {
                                    ui.label(label("COLOUR 2"));
                                    if ui.color_edit_button_srgb(&mut layer.effect.params.color2).changed() {
                                        ch = true;
                                    }
                                }
                            });
                        }
                        if optional_two {
                            ui.horizontal(|ui| {
                                if ui.checkbox(&mut layer.effect.params.two_colors, "Two colours").changed() {
                                    ch = true;
                                }
                                if layer.effect.params.two_colors {
                                    ui.label(label("COLOUR 2"));
                                    if ui.color_edit_button_srgb(&mut layer.effect.params.color2).changed() {
                                        ch = true;
                                    }
                                }
                            });
                        }
                        if !uses_colour1 {
                            ui.label(note(ui, &format!("{} uses fixed colours or brightness only; it has no colour picker.", fx_kind.label())));
                        }
                        ui.add_space(2.0);
                        ui.label(label("BLEND MODE"));
                        let old_blend = layer.blend;
                        let mut blend = old_blend;
                        ComboBox::from_id_salt("studio_blend").selected_text(blend.label()).width(ui.available_width()).show_ui(ui, |ui| {
                            for b in BlendMode::all() {
                                ui.selectable_value(&mut blend, b, b.label());
                            }
                        });
                        if blend != old_blend {
                            layer.blend = blend;
                            ch = true;
                        }
                        ui.add_space(2.0);
                        ui.label(label("OPACITY"));
                        let mut op = layer.opacity * 100.0;
                        if razer_slider(ui, &mut op, 0.0, 100.0, (right_w - 40.0).min(260.0), "0", "100", 0) {
                            layer.opacity = (op / 100.0).clamp(0.0, 1.0);
                            ch = true;
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut layer.enabled, "Enabled").changed() {
                                ch = true;
                            }
                            if ui.checkbox(&mut layer.locked, "Lock mask").changed() {
                                ch = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(label("LED MASK"));
                        if layer.locked {
                            ui.label(RichText::new("Mask is locked. Unlock Lock mask to change it.").size(11.0).color(AMBER));
                        }
                        ui.add_enabled_ui(!layer.locked, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let mask_lock_reason = "Mask is locked. Unlock Lock mask to change it.";
                                if secondary_button(ui, "All LEDs").on_disabled_hover_text(mask_lock_reason).clicked() {
                                    fill_all = true;
                                }
                                if secondary_button(ui, "No LEDs").on_disabled_hover_text(mask_lock_reason).clicked() {
                                    fill_none = true;
                                }
                                if secondary_button(ui, "Invert").on_disabled_hover_text(mask_lock_reason).clicked() {
                                    fill_invert = true;
                                }
                            });
                        });
                        ui.label(note(ui, "The mask controls where this layer draws. Select tool toggles LEDs one by one. Bucket and Pen paint over the whole stack."));
                        ui.add_space(6.0);
                        if danger_button(ui, "Delete layer").clicked() {
                            delete = true;
                        }
                    });
                if fill_all {
                    if layer.locked {
                        app.err("Layer mask is locked. Unlock it to change the mask.");
                    } else {
                        layer.fill_mask(zones, true);
                        ch = true;
                    }
                }
                if fill_none {
                    if layer.locked {
                        app.err("Layer mask is locked. Unlock it to change the mask.");
                    } else {
                        layer.fill_mask(zones, false);
                        ch = true;
                    }
                }
                if fill_invert {
                    if layer.locked {
                        app.err("Layer mask is locked. Unlock it to change the mask.");
                    } else {
                        layer.invert_mask(zones);
                        ch = true;
                    }
                }
                if ch {
                    if let Some(slot) = app.data.studio.layers.get_mut(idx) {
                        *slot = layer;
                    }
                    app.dirty();
                }
                if delete {
                    app.data.studio.layers.remove(idx);
                    app.studio_selected_layer = app.data.studio.layers.first().map(|l| l.id.clone());
                    app.dirty();
                    app.info("Layer deleted.");
                }
            }
        });
    });

    if push_clicked {
        app.push_studio_key_at(&app.studio_target.clone(), time);
    }
}
