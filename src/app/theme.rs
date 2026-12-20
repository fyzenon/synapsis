#![allow(dead_code)]
//! Dark visual language for Synapsis: deep navy surfaces, acid-green primary,
//! cyan and magenta Chroma accents.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(7, 10, 15);
pub const SIDEBAR: Color32 = Color32::from_rgb(10, 14, 21);
pub const TOPBAR: Color32 = Color32::from_rgb(9, 13, 20);
pub const SURFACE: Color32 = Color32::from_rgb(15, 22, 34);
pub const SURFACE_2: Color32 = Color32::from_rgb(20, 30, 46);
pub const SURFACE_3: Color32 = Color32::from_rgb(27, 40, 60);
pub const BORDER: Color32 = Color32::from_rgb(31, 45, 66);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(24, 35, 52);
pub const ACCENT: Color32 = Color32::from_rgb(68, 240, 138);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(20, 64, 44);
pub const CYAN: Color32 = Color32::from_rgb(45, 212, 239);
pub const MAGENTA: Color32 = Color32::from_rgb(255, 86, 196);
pub const AMBER: Color32 = Color32::from_rgb(255, 184, 77);
pub const RED: Color32 = Color32::from_rgb(255, 92, 108);
pub const PURPLE: Color32 = Color32::from_rgb(162, 104, 255);
pub const TEXT: Color32 = Color32::from_rgb(232, 238, 247);
pub const TEXT_DIM: Color32 = Color32::from_rgb(159, 176, 199);
pub const MUTED: Color32 = Color32::from_rgb(98, 115, 138);
pub const DARK_TEXT: Color32 = Color32::from_rgb(5, 16, 10);

pub fn setup(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(8, 12, 19);
    visuals.faint_bg_color = Color32::from_rgb(13, 19, 29);
    visuals.code_bg_color = Color32::from_rgb(11, 16, 25);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = CYAN;
    visuals.warn_fg_color = AMBER;
    visuals.error_fg_color = RED;

    visuals.selection.bg_fill = Color32::from_rgb(23, 72, 50);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SOFT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    visuals.widgets.inactive.bg_fill = SURFACE_2;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.bg_fill = SURFACE_3;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(30, 58, 52);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(30, 58, 52);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.bg_fill = SURFACE_2;
    visuals.widgets.open.weak_bg_fill = SURFACE_2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(13.0, 7.0);
    style.spacing.interact_size = egui::vec2(40.0, 32.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(25.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
    ]
    .into();
    ctx.set_style(style);
}

pub fn h1(text: impl Into<String>) -> RichText {
    RichText::new(text).size(28.0).strong().color(TEXT)
}

pub fn h2(text: impl Into<String>) -> RichText {
    RichText::new(text).size(18.0).strong().color(TEXT)
}

pub fn h3(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).strong().color(TEXT)
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.5).color(TEXT_DIM)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(MUTED)
}

pub fn label(text: impl Into<String>) -> RichText {
    RichText::new(text).size(11.0).color(MUTED).strong()
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(TEXT_DIM).monospace()
}

pub fn accent_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).strong().color(ACCENT)
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn soft_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(12, 18, 28))
        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

pub fn banner_frame(color: Color32) -> egui::Frame {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 20);
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

pub fn rgb_color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}
