#![allow(dead_code)]
//! Shared cards, chips, buttons and the LED mesh painter.

use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use super::theme::*;
use crate::core::model::{DeviceSpec, LayoutKind, Rgb};

// ---------------------------------------------------------------------------
// Buttons and toggles
// ---------------------------------------------------------------------------

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).size(13.5).strong().color(DARK_TEXT))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 34.0)),
    )
}

pub fn secondary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).size(13.0).color(TEXT))
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

/// Primary button that can be disabled. A disabled button is dimmed by egui and shows the plain
/// reason on hover; callers also print the reason next to it.
pub fn primary_button_with(ui: &mut Ui, text: &str, enabled: bool, reason: &str) -> Response {
    let resp = ui.add_enabled(
        enabled,
        Button::new(RichText::new(text).size(13.5).strong().color(DARK_TEXT))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 34.0)),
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
        Button::new(RichText::new(text).size(13.0).color(TEXT))
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    );
    if enabled {
        resp
    } else {
        resp.on_disabled_hover_text(reason)
    }
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).size(12.5).color(TEXT_DIM))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(7),
    )
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).size(13.0).strong().color(Color32::from_rgb(255, 220, 224)))
            .fill(Color32::from_rgb(74, 26, 34))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 52, 66)))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 32.0)),
    )
}

/// Small pill button used for booleans. Returns true when clicked.
pub fn toggle_chip(ui: &mut Ui, value: &mut bool, on_text: &str, off_text: &str) -> bool {
    let (fill, stroke, fg, text) = if *value {
        (
            Color32::from_rgb(21, 66, 46),
            Stroke::new(1.0_f32, ACCENT),
            ACCENT,
            on_text.to_string(),
        )
    } else {
        (SURFACE_2, Stroke::new(1.0_f32, BORDER), TEXT_DIM, off_text.to_string())
    };
    let resp = ui.add(
        Button::new(RichText::new(text).size(12.0).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(20)
            .min_size(Vec2::new(0.0, 26.0)),
    );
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
                (Color32::from_rgb(21, 66, 46), Stroke::new(1.0_f32, ACCENT), ACCENT)
            } else {
                (SURFACE_2, Stroke::new(1.0_f32, BORDER), TEXT_DIM)
            };
            let resp = ui.add(
                Button::new(RichText::new(*text).size(12.0).color(fg).strong())
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(7)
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
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(10.0).strong().color(color)).selectable(false));
        })
        .response
}

pub fn neutral_badge(ui: &mut Ui, text: &str) -> Response {
    badge(ui, text, TEXT_DIM)
}

pub fn banner(ui: &mut Ui, color: Color32, title: &str, text: &str) {
    banner_frame(color).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(12.5).strong().color(color));
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(TEXT_DIM)).wrap());
        });
    });
}

pub fn status_dot(ui: &mut Ui, on: bool, text: &str) {
    let color = if on { ACCENT } else { AMBER };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    ui.label(RichText::new(text).size(12.0).color(TEXT_DIM));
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
        ui.label(RichText::new(key).size(12.0).color(MUTED));
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            // Truncate long values (file paths, interface paths) inside the row so they never
            // overlap the key label; hover shows the full text.
            let resp = ui.add(egui::Label::new(RichText::new(value).size(12.0).color(TEXT_DIM).monospace()).truncate());
            if value.chars().count() > 20 {
                resp.on_hover_text(value);
            }
        });
    });
}

pub fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER_SOFT);
    ui.add_space(4.0);
}

/// Clickable custom card. Returns the inner response of the frame.
pub fn selectable_card<R>(
    ui: &mut Ui,
    selected: bool,
    id: impl std::hash::Hash,
    add: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let stroke = if selected { Stroke::new(1.3_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) };
    let fill = if selected { Color32::from_rgb(17, 29, 36) } else { SURFACE };
    let frame = Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14));
    let inner = frame.show(ui, add);
    let resp = ui.interact(inner.response.rect, ui.id().with(id), Sense::click());
    (resp, inner.inner)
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
    let c = if dim { [16, 22, 32] } else { color };
    if !dim && (c[0] > 8 || c[1] > 8 || c[2] > 8) {
        let glow = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 38);
        painter.rect_filled(rect.expand(2.5), CornerRadius::same(radius.saturating_add(2)), glow);
    }
    painter.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(c[0], c[1], c[2]));
    let stroke_color = if selected {
        Stroke::new(2.0_f32, Color32::WHITE)
    } else if dim {
        Stroke::new(1.0_f32, Color32::from_rgb(34, 46, 64))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 26))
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
    painter.rect_filled(rect.expand(10.0), CornerRadius::same(14), Color32::from_rgb(9, 13, 21));
    for (zone, cell) in mesh_cells(rect, layout) {
        let color = colors.get(zone).copied().unwrap_or([8, 12, 18]);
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
    painter.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(10, 14, 22));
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
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(width - 28.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label_text).size(11.0).strong().color(MUTED));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, accent);
                    });
                });
                ui.label(RichText::new(value).size(27.0).strong().color(TEXT));
                ui.label(RichText::new(sub).size(11.5).color(TEXT_DIM));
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
            ui.label(RichText::new(kicker.to_ascii_uppercase()).size(10.5).strong().color(ACCENT));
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
        ui.add_sized([150.0, 22.0], egui::Label::new(RichText::new(label_text).size(12.5).color(TEXT_DIM)));
        add(ui);
    });
}

pub fn tiny_tag(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(10.0).strong().color(color).monospace());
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
        ui.painter().circle_stroke(c, 17.0, Stroke::new(2.0_f32, BORDER));
        ui.painter().line_segment([c + Vec2::new(-7.0, 0.0), c + Vec2::new(7.0, 0.0)], Stroke::new(2.0_f32, MUTED));
        ui.add_space(6.0);
        ui.label(RichText::new(title).size(14.0).strong().color(TEXT_DIM));
        ui.label(RichText::new(text).size(12.0).color(MUTED));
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
    RichText::new(text).size(11.5).color(MUTED)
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
        ui.label(RichText::new(&report.title).size(13.0).strong().color(TEXT));
        badge(ui, &format!("{sent} SENT"), ACCENT);
        badge(ui, &format!("{skipped} SKIPPED"), AMBER);
        badge(ui, &format!("{failed} FAILED"), if failed > 0 { RED } else { MUTED });
    });
    ui.add_space(4.0);
    for line in &report.lines {
        let (color, tag) = match line.status {
            super::ApplyStatus::Sent => (ACCENT, "SENT"),
            super::ApplyStatus::Skipped => (AMBER, "SKIPPED"),
            super::ApplyStatus::Failed => (RED, "FAILED"),
        };
        ui.horizontal_wrapped(|ui| {
            badge(ui, tag, color);
            ui.label(RichText::new(format!("{} · {}", line.device, line.category)).size(12.0).strong().color(TEXT));
        });
        ui.label(RichText::new(&line.text).size(11.5).color(TEXT_DIM));
        ui.add_space(4.0);
    }
}
