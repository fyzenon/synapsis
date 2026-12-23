#![allow(dead_code)]
//! Shared cards, chips, buttons and the LED mesh painter.

use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use super::theme::*;
use crate::core::model::{DeviceSpec, LayoutKind, Rgb};

// ---------------------------------------------------------------------------
// Buttons and toggles
// ---------------------------------------------------------------------------

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let enabled = ui.is_enabled();
    let resp = ui.add(
        Button::new(
            RichText::new(text)
                .size(15.0)
                .strong()
                .color(if enabled { on_accent() } else { ink() }),
        )
            .fill(if enabled { accent() } else { surface_2() })
            .stroke(if enabled { Stroke::NONE } else { Stroke::new(1.0_f32, border()) })
            .corner_radius(CornerRadius::same(button_radius()))
            .min_size(Vec2::new(0.0, 34.0)),
    );
    resp.on_hover_text(format!("{text}: click to run this action."))
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    let resp = ui.add(
        Button::new(RichText::new(text).size(14.0).color(ink()))
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(CornerRadius::same(button_radius()))
            .min_size(Vec2::new(0.0, 32.0)),
    );
    resp.on_hover_text(format!("{text}: click to run this action."))
}

/// Primary button that can be disabled. A disabled button is dimmed by egui and shows the plain
/// reason on hover; callers also print the reason next to it.
pub fn primary_button_with(ui: &mut Ui, text: &str, enabled: bool, reason: &str) -> Response {
    let resp = ui.add_enabled(
        enabled,
        Button::new(
            RichText::new(text)
                .size(12.5)
                .strong()
                .color(if enabled { on_accent() } else { ink() }),
        )
            .fill(if enabled { accent() } else { surface_2() })
            .stroke(if enabled { Stroke::NONE } else { Stroke::new(1.0_f32, border()) })
            .corner_radius(CornerRadius::same(button_radius()))
            .min_size(Vec2::new(0.0, 32.0)),
    );
    if enabled {
        resp
    } else {
        resp.on_disabled_hover_text(reason)
    }
}

/// Secondary button that can be disabled. Shows the plain reason on hover when disabled.
pub fn secondary_button_with(ui: &mut Ui, text: &str, enabled: bool, reason: &str) -> Response {
    let resp = ui.add_enabled(
        enabled,
        Button::new(RichText::new(text).size(12.5).color(ink()))
            .fill(surface_2())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(CornerRadius::same(button_radius()))
            .min_size(Vec2::new(0.0, 30.0)),
    );
    if enabled {
        resp
    } else {
        resp.on_disabled_hover_text(reason)
    }
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    let resp = ui.add(
        Button::new(RichText::new(text).size(14.0).color(text_dim()))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(button_radius())),
    );
    resp.on_hover_text(format!("{text}: click to run this action."))
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).size(13.0).strong().color(danger_text()))
            .fill(danger_fill())
            .stroke(Stroke::new(1.0_f32, danger_stroke()))
            .corner_radius(CornerRadius::same(button_radius().saturating_add(2)))
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

/// Small pill button used for booleans. Returns true when clicked.
pub fn toggle_chip(ui: &mut Ui, value: &mut bool, on_text: &str, off_text: &str) -> bool {
    let (fill, stroke, fg, text) = if *value {
        (accent(), Stroke::NONE, on_accent(), on_text.to_string())
    } else {
        (surface_2(), Stroke::new(1.0_f32, border()), text_dim(), off_text.to_string())
    };
    let resp = ui.add(
        Button::new(RichText::new(text).size(13.5).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(pill_radius()))
            .min_size(Vec2::new(0.0, 28.0)),
    );
    let resp = resp.on_hover_text(if *value { format!("{on_text}: click to turn this off.") } else { format!("{off_text}: click to turn this on.") });
    if resp.clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}

/// Horizontal row of selectable chips. Returns true if the value changed.
pub fn choice_chips<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (opt, text) in options {
            let selected = *value == *opt;
            let (fill, stroke, fg) = if selected {
                (accent(), Stroke::NONE, on_accent())
            } else {
                (surface_2(), Stroke::new(1.0_f32, border()), text_dim())
            };
            let resp = ui.add(
                Button::new(RichText::new(*text).size(13.0).color(fg).strong())
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(pill_radius()))
                    .min_size(Vec2::new(0.0, 28.0)),
            );
            if resp.clicked() && !selected {
                *value = *opt;
                changed = true;
            }
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// Labels, badges, banners
// ---------------------------------------------------------------------------

pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let bg = alpha(color, 26);
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, alpha(color, 110)))
        .corner_radius(CornerRadius::same(badge_radius()))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            // Badges never wrap their own text: in a wrapped row the whole badge moves to the
            // next line instead of the words breaking into a vertical stack.
            ui.add(egui::Label::new(RichText::new(text).size(11.5).strong().color(color)).selectable(false).wrap_mode(egui::TextWrapMode::Extend));
        })
        .response
}

pub fn neutral_badge(ui: &mut Ui, text: &str) -> Response {
    badge(ui, text, text_dim())
}

pub fn banner(ui: &mut Ui, color: Color32, title: &str, text: &str) {
    banner_frame(color).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(12.5).strong().color(color));
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(text_dim())).wrap());
        });
    });
}

pub fn status_dot(ui: &mut Ui, on: bool, text: &str) {
    let color = if on { accent() } else { amber() };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.label(RichText::new(text).size(12.0).color(text_dim()));
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(h2(title));
    if !subtitle.is_empty() {
        ui.label(body(subtitle));
    }
    ui.add_space(6.0);
}

pub fn kv_row(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(13.5).color(muted_fg()));
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            // Truncate long values (file paths, interface paths) inside the row so they never
            // overlap the key label; hover shows the full text.
            let resp = ui.add(egui::Label::new(RichText::new(value).size(13.5).color(text_dim()).monospace()).truncate());
            if value.chars().count() > 20 {
                resp.on_hover_text(value);
            }
        });
    });
}

pub fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, border_soft());
    ui.add_space(4.0);
}

/// Clickable custom card. Returns the inner response of the frame.
pub fn selectable_card<R>(
    ui: &mut Ui,
    selected: bool,
    id: impl std::hash::Hash,
    add: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let stroke = if selected { Stroke::new(1.3_f32, accent()) } else { Stroke::new(1.0_f32, border()) };
    let fill = if selected { card_selected() } else { surface() };
    let frame = Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(card_radius()))
        .inner_margin(Margin::same(14));
    let inner = frame.show(ui, add);
    let resp = ui.interact(inner.response.rect, ui.id().with(id), Sense::click());
    (resp, inner.inner)
}

// ---------------------------------------------------------------------------
// Razer-style controls (Round 14 layout spec)
// ---------------------------------------------------------------------------

/// Green uppercase card heading (e.g. BRIGHTNESS, AUDIO EQUALIZER).
pub fn card_heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_ascii_uppercase()).size(14.0).strong().color(accent()));
}

/// Small circled help mark: hover shows the tip after about one second, click pins the
/// explanatory text open next to it (click again to close).
pub fn help_dot(ui: &mut Ui, tip: &str) {
    let id = ui.make_persistent_id(("help_dot_pinned", tip));
    let pinned = ui.memory(|m| m.data.get_temp::<bool>(id).unwrap_or(false));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::click());
    let ring = if pinned { accent() } else { alpha(muted_fg(), 150) };
    ui.painter().circle_stroke(rect.center(), 6.5, Stroke::new(1.0_f32, ring));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", FontId::proportional(9.5), if pinned { accent() } else { muted_fg() });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    if resp.clicked() {
        ui.memory_mut(|m| {
            let cur = m.data.get_temp::<bool>(id).unwrap_or(false);
            m.data.insert_temp(id, !cur);
        });
    }
    if ui.memory(|m| m.data.get_temp::<bool>(id).unwrap_or(false)) {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(360.0);
            ui.label(RichText::new(tip).size(12.5).color(ink()));
        });
    }
}

/// Card heading row: green heading at the left, help mark at the right.
pub fn card_heading_row(ui: &mut Ui, text: &str, tip: &str) {
    ui.horizontal(|ui| {
        card_heading(ui, text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            help_dot(ui, tip);
        });
    });
}

/// Uppercase grey section label used in Settings and list stacks.
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text.to_ascii_uppercase()).size(if small_caps() { 10.5 } else { 12.0 }).strong().color(muted_fg()));
}

/// Razer-style pill toggle: 34x16 track, grey off, green on, round white knob.
pub fn razer_toggle(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 18.0), Sense::click());
        let on = *value;
        let track = if on { accent() } else { toggle_off() };
        ui.painter().rect_filled(rect, CornerRadius::same(9), track);
        let knob_x = if on { rect.right() - 9.0 } else { rect.left() + 9.0 };
        ui.painter().circle_filled(egui::pos2(knob_x, rect.center().y), 7.0, knob_color());
        if resp.clicked() && ui.is_enabled() {
            *value = !on;
            changed = true;
        }
        let tip = if label.is_empty() { "Click to switch on or off.".to_string() } else { format!("{label}: click to switch on or off.") };
        let _ = resp.on_hover_text(tip);
        if !label.is_empty() {
            ui.label(RichText::new(label).size(14.0).color(ink())).on_hover_text(format!("{label}: click the switch to turn it on or off."));
        }
    });
    changed
}

/// Green solid pill tabs (device strip / page strip). Selected = green pill, dark text.
pub fn razer_tabs<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for (opt, text) in options {
            let selected = *value == *opt;
            let (fill, fg) = if selected {
                (accent(), on_accent())
            } else {
                (Color32::TRANSPARENT, tab_text())
            };
            let resp = ui.add(
                Button::new(RichText::new(text.to_ascii_uppercase()).size(13.0).strong().color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(pill_radius()))
                    .min_size(Vec2::new(96.0, 30.0)),
            );
            if resp.clicked() && !selected {
                *value = *opt;
                changed = true;
            }
        }
    });
    changed
}

/// Razer-style horizontal slider: thin green track, round green thumb, value box above the
/// thumb and min/max labels at the ends. Returns true when the value changed.
pub fn razer_slider(ui: &mut Ui, value: &mut f32, min: f32, max: f32, width: f32, min_label: &str, max_label: &str, decimals: usize) -> bool {
    razer_slider_ex(ui, value, min, max, width, min_label, max_label, decimals).0
}

/// Same slider, also reporting the second value as true on the frame the pointer is released
/// (drag ended) or a click commits a value. Callers use it to send one write per user change.
pub fn razer_slider_commit(ui: &mut Ui, value: &mut f32, min: f32, max: f32, width: f32, min_label: &str, max_label: &str, decimals: usize) -> (bool, bool) {
    razer_slider_ex(ui, value, min, max, width, min_label, max_label, decimals)
}

fn razer_slider_ex(ui: &mut Ui, value: &mut f32, min: f32, max: f32, width: f32, min_label: &str, max_label: &str, decimals: usize) -> (bool, bool) {
    let width = width.max(80.0);
    // One widget with click-and-drag sense. Do not allocate a hover widget and then
    // interact again with a second id: that path made sliders dead after a toggle.
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::click_and_drag());
    let committed = resp.drag_stopped() || resp.clicked();
    let _ = resp.clone().on_hover_text(format!("Drag or click to set the value ({min_label} to {max_label}). Changes apply to the device automatically."));
    let track_x0 = rect.left() + 8.0;
    let track_x1 = rect.right() - 8.0;
    let track_y = rect.top() + 34.0;
    let span = (max - min).max(0.0001);
    let mut changed = false;
    if ui.is_enabled() && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - track_x0) / (track_x1 - track_x0)).clamp(0.0, 1.0);
            let mut nv = min + t * span;
            if decimals == 0 {
                nv = nv.round();
            } else {
                let f = 10f32.powi(decimals as i32);
                nv = (nv * f).round() / f;
            }
            if (nv - *value).abs() > 0.0001 {
                *value = nv.clamp(min, max);
                changed = true;
            }
        }
    }
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let thumb_x = track_x0 + t * (track_x1 - track_x0);
    let painter = ui.painter();
    painter.rect_filled(egui::Rect::from_min_max(egui::pos2(track_x0, track_y - 2.0), egui::pos2(track_x1, track_y + 2.0)), 2.0, track_color());
    painter.rect_filled(egui::Rect::from_min_max(egui::pos2(track_x0, track_y - 2.0), egui::pos2(thumb_x, track_y + 2.0)), 2.0, accent());
    painter.circle_filled(egui::pos2(thumb_x, track_y), 6.0, accent());
    // Value box above the thumb.
    let value_text = if decimals == 0 { format!("{:.0}", *value) } else { format!("{:.*}", decimals, *value) };
    let box_w = (value_text.len() as f32 * 8.0 + 14.0).max(30.0);
    let bx = (thumb_x - box_w / 2.0).clamp(rect.left(), rect.right() - box_w);
    let brect = egui::Rect::from_min_size(egui::pos2(bx, rect.top() + 2.0), Vec2::new(box_w, 20.0));
    painter.rect_filled(brect, CornerRadius::same(3), input_bg());
    painter.rect_stroke(brect, CornerRadius::same(3), Stroke::new(1.0_f32, value_border()), egui::StrokeKind::Inside);
    painter.text(brect.center(), Align2::CENTER_CENTER, value_text, FontId::proportional(11.0), accent());
    painter.text(egui::pos2(track_x0, track_y + 9.0), Align2::LEFT_TOP, min_label, FontId::proportional(11.0), muted_fg());
    painter.text(egui::pos2(track_x1, track_y + 9.0), Align2::RIGHT_TOP, max_label, FontId::proportional(11.0), muted_fg());
    (changed, committed)
}

/// Integer wrapper for `razer_slider`.
pub fn razer_slider_i32(ui: &mut Ui, value: &mut i32, min: i32, max: i32, width: f32, min_label: &str, max_label: &str) -> bool {
    razer_slider_i32_commit(ui, value, min, max, width, min_label, max_label).0
}

/// Integer wrapper that also reports the pointer release (commit) frame.
pub fn razer_slider_i32_commit(ui: &mut Ui, value: &mut i32, min: i32, max: i32, width: f32, min_label: &str, max_label: &str) -> (bool, bool) {
    let mut v = *value as f32;
    let (_, committed) = razer_slider_ex(ui, &mut v, min as f32, max as f32, width, min_label, max_label, 0);
    let nv = v.round() as i32;
    if nv != *value {
        *value = nv;
        (true, committed)
    } else {
        (false, committed)
    }
}

// ---------------------------------------------------------------------------
// DPI slider and stage editor
// ---------------------------------------------------------------------------

/// Snap-to-step DPI slider with a clear value and an exact number box next to it.
/// Slider drags snap to `step`; the number box accepts any exact DPI in min..=max.
/// Returns true when the value changed. The caller saves the setting and the
/// auto-apply scheduler sends it live and coalesced.
pub fn dpi_slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, step: u32) -> bool {
    let min = min.max(1);
    let max = max.max(min);
    let step = step.max(1);
    let original = *value;
    let mut v = (*value).clamp(min, max);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
        let box_w = 128.0;
        let slider_w = (ui.available_width() - box_w - 12.0).clamp(170.0, 560.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(slider_w, 46.0), Sense::click_and_drag());
        let track_x0 = rect.left() + 8.0;
        let track_x1 = rect.right() - 8.0;
        let track_y = rect.top() + 18.0;
        if ui.is_enabled() && (resp.dragged() || resp.clicked()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - track_x0) / (track_x1 - track_x0)).clamp(0.0, 1.0);
                let raw = min as f32 + t * (max - min) as f32;
                let snapped = ((raw / step as f32).round() * step as f32).round() as u32;
                let nv = snapped.clamp(min, max);
                if nv != v {
                    v = nv;
                }
            }
        }
        let t = ((v - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
        let thumb_x = track_x0 + t * (track_x1 - track_x0);
        let painter = ui.painter();
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(track_x0, track_y - 3.0), egui::pos2(track_x1, track_y + 3.0)), 3.0, track_color());
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(track_x0, track_y - 3.0), egui::pos2(thumb_x, track_y + 3.0)), 3.0, accent());
        for i in 0..=4 {
            let tx = track_x0 + (i as f32 / 4.0) * (track_x1 - track_x0);
            painter.line_segment([egui::pos2(tx, track_y + 9.0), egui::pos2(tx, track_y + 13.0)], Stroke::new(1.0_f32, muted_fg()));
        }
        let hovered = resp.hovered();
        painter.circle_filled(egui::pos2(thumb_x, track_y), if hovered { 8.5 } else { 7.0 }, if hovered { accent_hover() } else { accent() });
        painter.circle_stroke(egui::pos2(thumb_x, track_y), if hovered { 8.5 } else { 7.0 }, Stroke::new(1.5_f32, input_bg()));
        painter.text(egui::pos2(track_x0, track_y + 24.0), Align2::LEFT_TOP, format!("{min}"), FontId::proportional(10.5), muted_fg());
        painter.text(egui::pos2(track_x1, track_y + 24.0), Align2::RIGHT_TOP, format!("{max}"), FontId::proportional(10.5), muted_fg());
        let _ = resp.on_hover_text(format!("Drag or click to change DPI in {step} DPI steps ({min} to {max}). Applies live."));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            ui.label(label("EXACT DPI"));
            let r = ui
                .add(egui::DragValue::new(&mut v).range(min..=max).speed(1.0).update_while_editing(false).suffix(" DPI"))
                .on_hover_text(format!("Type an exact DPI from {min} to {max}, or drag for small changes. Press Enter or click away to apply. Typed values are not snapped; the device accepts its own DPI step and the read-back reports an error for values it refuses."));
            if r.changed() {
                v = v.clamp(min, max);
            }
        });
    });
    if v != original {
        *value = v;
        true
    } else {
        false
    }
}

/// DPI stages editor: stage chips, active value, snapped slider and exact number box.
/// `stages` is the saved DPI list; the active stage's DPI is the live value sent to the device.
pub fn dpi_stage_editor(ui: &mut Ui, stages: &mut Vec<u32>, active: &mut usize, min: u32, max: u32, step: u32, max_stages: usize, allow_add_remove: bool) -> bool {
    let mut changed = false;
    if stages.is_empty() {
        stages.push(1600.clamp(min, max));
        *active = 0;
        changed = true;
    }
    if *active >= stages.len() {
        *active = stages.len() - 1;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        ui.label(label("STAGES"));
        for i in 0..stages.len() {
            let selected = *active == i;
            let text = format!("Stage {} · {} DPI", i + 1, stages[i]);
            let btn = egui::Button::new(RichText::new(text).size(12.5).strong().color(if selected { on_accent() } else { text_dim() }))
                .fill(if selected { accent() } else { surface_2() })
                .stroke(if selected { Stroke::NONE } else { Stroke::new(1.0_f32, border()) })
                .corner_radius(CornerRadius::same(pill_radius()))
                .min_size(Vec2::new(0.0, 28.0));
            if ui.add(btn).on_hover_text(format!("Make stage {} active. Its DPI ({}) is sent to the device and read back.", i + 1, stages[i])).clicked() && !selected {
                *active = i;
                changed = true;
            }
        }
        if allow_add_remove && stages.len() < max_stages {
            let add = egui::Button::new(RichText::new("+ Add stage").size(12.0).color(text_dim()))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, border()))
                .corner_radius(CornerRadius::same(pill_radius()))
                .min_size(Vec2::new(0.0, 28.0));
            if ui.add(add).on_hover_text("Add a saved DPI stage (up to the device stage limit).").clicked() {
                let last = stages.last().copied().unwrap_or(1600);
                let next = ((last as f32 * 1.5) as u32).clamp(min, max);
                stages.push(next);
                changed = true;
            }
        }
    });
    let idx = (*active).min(stages.len() - 1);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} DPI", stages[idx])).size(24.0).strong().color(accent()));
        ui.label(RichText::new(format!("Stage {} of {} · active", idx + 1, stages.len())).size(12.0).color(text_dim()));
    });
    ui.add_space(6.0);
    let mut val = stages[idx];
    if dpi_slider(ui, &mut val, min, max, step) {
        stages[idx] = val;
        changed = true;
    }
    if allow_add_remove && stages.len() > 1 {
        ui.add_space(4.0);
        if ghost_button(ui, &format!("Remove stage {}", idx + 1)).on_hover_text("Remove the active saved stage. Another stage becomes active.").clicked() {
            stages.remove(idx);
            *active = idx.min(stages.len() - 1);
            changed = true;
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// LED mesh painter
// ---------------------------------------------------------------------------

pub fn mesh_dims(layout: LayoutKind) -> (usize, usize) {
    match layout {
        LayoutKind::Keyboard => (15, 5),
        LayoutKind::Mouse => (4, 2),
        LayoutKind::HeadsetRing => (3, 3),
        LayoutKind::Mousepad => (7, 4),
        LayoutKind::Controller => (4, 3),
        LayoutKind::Speaker => (5, 2),
        LayoutKind::Generic => (4, 3),
    }
}

/// Compute rounded-square tile rectangles for each LED zone inside `rect`, row-major.
/// Every tile is a square: the side is the smaller grid cell dimension, and the whole grid
/// is centered in `rect` so lighting zones never stretch into rounded rectangles.
pub fn mesh_cells(rect: Rect, layout: LayoutKind) -> Vec<(usize, Rect)> {
    let (cols, rows) = mesh_dims(layout);
    let gap = if layout == LayoutKind::Keyboard { 5.0 } else { 7.0 };
    let cw = ((rect.width() - gap * (cols as f32 - 1.0)) / cols as f32).max(2.0);
    let ch = ((rect.height() - gap * (rows as f32 - 1.0)) / rows as f32).max(2.0);
    let side = cw.min(ch).max(2.0);
    let grid_w = side * cols as f32 + gap * (cols as f32 - 1.0);
    let grid_h = side * rows as f32 + gap * (rows as f32 - 1.0);
    let x0 = rect.center().x - grid_w / 2.0;
    let y0 = rect.center().y - grid_h / 2.0;
    let mut cells = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let x = x0 + col as f32 * (side + gap);
            let y = y0 + row as f32 * (side + gap);
            cells.push((row * cols + col, Rect::from_min_size(egui::pos2(x, y), Vec2::new(side, side))));
        }
    }
    cells
}

fn tile_radius(layout: LayoutKind, rect: Rect) -> u8 {
    match layout {
        LayoutKind::Keyboard => 6,
        LayoutKind::HeadsetRing => (rect.width().min(rect.height()) * 0.28).clamp(4.0, 16.0) as u8,
        _ => (rect.width().min(rect.height()) * 0.16).clamp(3.0, 10.0) as u8,
    }
}

/// Paint one LED tile with a soft glow.
pub fn paint_led_tile(painter: &egui::Painter, rect: Rect, color: Rgb, layout: LayoutKind, dim: bool, selected: bool) {
    let radius = tile_radius(layout, rect);
    let c = if dim { mesh_dim_rgb() } else { color };
    if !dim && (c[0] > 8 || c[1] > 8 || c[2] > 8) {
        let glow = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 38);
        painter.rect_filled(rect.expand(2.5), CornerRadius::same(radius.saturating_add(2)), glow);
    }
    painter.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(c[0], c[1], c[2]));
    let stroke_color = if selected {
        Stroke::new(2.0_f32, Color32::WHITE)
    } else if dim {
        Stroke::new(1.0_f32, mesh_dim_stroke())
    } else {
        Stroke::new(1.0_f32, if light() { Color32::from_rgba_unmultiplied(0, 0, 0, 32) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 26) })
    };
    painter.rect_stroke(rect, CornerRadius::same(radius), stroke_color, StrokeKind::Inside);
}

/// Paint a whole mesh in the given LED colours (indexed by zone).
pub fn paint_mesh(
    painter: &egui::Painter,
    rect: Rect,
    layout: LayoutKind,
    colors: &[Rgb],
    mask: Option<&[bool]>,
    selected_zone: Option<usize>,
) {
    // Subtle backplate.
    painter.rect_filled(rect.expand(10.0), CornerRadius::same(card_radius().saturating_add(6)), mesh_backplate());
    for (zone, cell) in mesh_cells(rect, layout) {
        let color = colors.get(zone).copied().unwrap_or(mesh_dim_rgb());
        let dim = mask.map(|m| !m.get(zone).copied().unwrap_or(true)).unwrap_or(false);
        paint_led_tile(painter, cell, color, layout, dim, selected_zone == Some(zone));
    }
}

/// Paint a small decorative mesh for cards, auto-sized to `size`.
pub fn mesh_preview(ui: &mut Ui, layout: LayoutKind, colors: &[Rgb], size: Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let inner = Rect::from_min_max(rect.min + Vec2::new(6.0, 6.0), rect.max - Vec2::new(6.0, 6.0));
    paint_mesh(ui.painter(), inner, layout, colors, None, None);
    resp
}

/// Draw a horizontal gradient bar from colours (used for effect cards and hero strips).
pub fn draw_strip(painter: &egui::Painter, rect: Rect, colors: &[Rgb], radius: u8) {
    painter.rect_filled(rect, CornerRadius::same(radius), strip_bg());
    if colors.is_empty() {
        return;
    }
    let n = colors.len().max(2);
    let steps = rect.width().max(1.0) as usize / 6;
    let steps = steps.clamp(8, 96);
    let seg_w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1).max(1) as f32;
        let f = t * (n - 1) as f32;
        let idx = (f.floor() as usize).min(n - 2).max(0);
        let frac = f - idx as f32;
        let a = colors[idx];
        let b = colors[(idx + 1).min(n - 1)];
        let c = [
            (a[0] as f32 * (1.0 - frac) + b[0] as f32 * frac) as u8,
            (a[1] as f32 * (1.0 - frac) + b[1] as f32 * frac) as u8,
            (a[2] as f32 * (1.0 - frac) + b[2] as f32 * frac) as u8,
        ];
        let seg = Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * seg_w, rect.top()),
            Vec2::new(seg_w + 0.5, rect.height()),
        );
        painter.rect_filled(seg, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
    }
    let _ = radius;
}

// ---------------------------------------------------------------------------
// Stat tile
// ---------------------------------------------------------------------------

/// Summary tile. Shows only the real counted value and its source line; there is no decorative
/// chart or invented trend data.
pub fn stat_tile(ui: &mut Ui, width: f32, label_text: &str, value: &str, sub: &str, accent: Color32) {
    ui.allocate_ui_with_layout(Vec2::new(width, 106.0), Layout::top_down(egui::Align::Min), |ui| {
        Frame::new()
            .fill(surface())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(CornerRadius::same(card_radius()))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(width - 28.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label_text).size(11.0).strong().color(muted_fg()));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, accent);
                    });
                });
                ui.label(RichText::new(value).size(27.0).strong().color(ink()));
                ui.label(RichText::new(sub).size(11.5).color(text_dim()));
            });
    });
}

// ---------------------------------------------------------------------------
// Page header
// ---------------------------------------------------------------------------

pub fn page_header(ui: &mut Ui, kicker: &str, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let left_max = (ui.available_width() - 400.0).max(360.0);
        ui.vertical(|ui| {
            ui.set_max_width(left_max);
            ui.label(RichText::new(kicker.to_ascii_uppercase()).size(10.5).strong().color(accent()));
            ui.label(h1(title));
            ui.label(body(subtitle));
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
        });
    });
    ui.add_space(10.0);
}

/// A labelled control row: label on the left, widget on the right.
pub fn field_row(ui: &mut Ui, label_text: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 22.0], egui::Label::new(RichText::new(label_text).size(12.5).color(text_dim())));
        add(ui);
    });
}

pub fn tiny_tag(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(11.5).strong().color(color).monospace());
}

/// Draw a device mesh automatically from a spec, using the supplied frame.
pub fn device_mesh(ui: &mut Ui, spec: &DeviceSpec, colors: &[Rgb], size: Vec2) -> Response {
    mesh_preview(ui, spec.layout, colors, size)
        .on_hover_text(format!("{} LED zones: {}", spec.mesh_zones(), spec.layout.label()))
}

/// Title row inside a card.
pub fn card_title(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(h3(title));
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui);
        });
    });
}

pub fn empty_state(ui: &mut Ui, title: &str, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
        let c = rect.center();
        ui.painter().circle_stroke(c, 17.0, Stroke::new(2.0_f32, border()));
        ui.painter().line_segment([c + Vec2::new(-7.0, 0.0), c + Vec2::new(7.0, 0.0)], Stroke::new(2.0_f32, muted_fg()));
        ui.add_space(6.0);
        ui.label(RichText::new(title).size(15.5).strong().color(text_dim()));
        ui.label(RichText::new(text).size(13.5).color(muted_fg()));
        ui.add_space(12.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_cells_are_rounded_squares_centered_in_the_rect() {
        for layout in [
            LayoutKind::Keyboard,
            LayoutKind::Mouse,
            LayoutKind::HeadsetRing,
            LayoutKind::Mousepad,
            LayoutKind::Controller,
            LayoutKind::Speaker,
            LayoutKind::Generic,
        ] {
            let rect = Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(420.0, 180.0));
            let cells = mesh_cells(rect, layout);
            let (cols, rows) = mesh_dims(layout);
            assert_eq!(cells.len(), cols * rows);
            for (zone, cell) in &cells {
                assert!((cell.width() - cell.height()).abs() < 0.001, "{layout:?} zone {zone} is not square: {} x {}", cell.width(), cell.height());
                assert!(cell.width() >= 2.0);
                assert!(cell.left() >= rect.left() - 0.01 && cell.right() <= rect.right() + 0.01, "{layout:?} zone {zone} leaves the rect horizontally");
                assert!(cell.top() >= rect.top() - 0.01 && cell.bottom() <= rect.bottom() + 0.01, "{layout:?} zone {zone} leaves the rect vertically");
            }
            let min_x = cells.iter().map(|(_, c)| c.left()).fold(f32::INFINITY, f32::min);
            let max_x = cells.iter().map(|(_, c)| c.right()).fold(f32::NEG_INFINITY, f32::max);
            let min_y = cells.iter().map(|(_, c)| c.top()).fold(f32::INFINITY, f32::min);
            let max_y = cells.iter().map(|(_, c)| c.bottom()).fold(f32::NEG_INFINITY, f32::max);
            assert!(((min_x + max_x) / 2.0 - rect.center().x).abs() < 0.01, "{layout:?} grid is not centered horizontally");
            assert!(((min_y + max_y) / 2.0 - rect.center().y).abs() < 0.01, "{layout:?} grid is not centered vertically");
        }
    }
}

/// Soft text note. Returns styled text so callers can pass it to `ui.label`.
pub fn note(_ui: &Ui, text: &str) -> RichText {
    RichText::new(text).size(13.5).color(muted_fg())
}

pub fn accent_dot(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    painter.circle_filled(center, 4.0, color);
}

pub fn center_text(painter: &egui::Painter, rect: Rect, text: &str, size: f32, color: Color32) {
    painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), color);
}

// ---------------------------------------------------------------------------
// Profile load / Chroma Sync reports
// ---------------------------------------------------------------------------

/// Draw a per-device result list (sent, skipped with reason, failed) from a profile load or
/// Chroma Sync action.
pub fn apply_report_lines(ui: &mut Ui, report: &super::ApplyReport) {
    let (sent, skipped, failed) = report.counts();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&report.title).size(13.0).strong().color(ink()));
        badge(ui, &format!("{sent} SENT"), accent());
        badge(ui, &format!("{skipped} SKIPPED"), amber());
        badge(ui, &format!("{failed} FAILED"), if failed > 0 { red() } else { muted_fg() });
    });
    ui.add_space(4.0);
    for line in &report.lines {
        let (color, tag) = match line.status {
            super::ApplyStatus::Sent => (accent(), "SENT"),
            super::ApplyStatus::Skipped => (amber(), "SKIPPED"),
            super::ApplyStatus::Failed => (red(), "FAILED"),
        };
        ui.horizontal_wrapped(|ui| {
            badge(ui, tag, color);
            ui.label(RichText::new(format!("{} · {}", line.device, line.category)).size(12.0).strong().color(ink()));
        });
        ui.label(RichText::new(&line.text).size(11.5).color(text_dim()));
        ui.add_space(4.0);
    }
}
