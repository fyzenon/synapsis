#![allow(dead_code)]
//! Dark Razer-style visual language for Synapsis: near-black app bar, charcoal body,
//! dark flat cards, one acid-green accent, restrained grey secondary text.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(28, 28, 28);
pub const SIDEBAR: Color32 = Color32::from_rgb(21, 21, 21);
pub const TOPBAR: Color32 = Color32::from_rgb(5, 5, 5);
pub const SURFACE: Color32 = Color32::from_rgb(16, 16, 16);
pub const SURFACE_2: Color32 = Color32::from_rgb(36, 36, 36);
pub const SURFACE_3: Color32 = Color32::from_rgb(42, 42, 42);
pub const BORDER: Color32 = Color32::from_rgb(38, 38, 38);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(30, 30, 30);
pub const ACCENT: Color32 = Color32::from_rgb(68, 214, 44);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(30, 58, 24);
pub const CYAN: Color32 = Color32::from_rgb(0, 168, 255);
pub const MAGENTA: Color32 = Color32::from_rgb(255, 86, 196);
pub const AMBER: Color32 = Color32::from_rgb(255, 184, 77);
pub const RED: Color32 = Color32::from_rgb(255, 92, 108);
pub const PURPLE: Color32 = Color32::from_rgb(162, 104, 255);
pub const TEXT: Color32 = Color32::from_rgb(242, 242, 242);
pub const TEXT_DIM: Color32 = Color32::from_rgb(184, 184, 184);
pub const MUTED: Color32 = Color32::from_rgb(154, 154, 154);
pub const DARK_TEXT: Color32 = Color32::from_rgb(8, 18, 10);

pub fn setup(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(12, 12, 12);
    visuals.faint_bg_color = Color32::from_rgb(21, 21, 21);
    visuals.code_bg_color = Color32::from_rgb(13, 13, 13);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(4);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = AMBER;
    visuals.error_fg_color = RED;

    visuals.selection.bg_fill = Color32::from_rgb(42, 86, 32);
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
    visuals.widgets.active.bg_fill = Color32::from_rgb(42, 86, 32);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(42, 86, 32);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.bg_fill = SURFACE_2;
    visuals.widgets.open.weak_bg_fill = SURFACE_2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(9.0, 9.0);
    style.spacing.button_padding = egui::vec2(13.0, 7.0);
    style.spacing.interact_size = egui::vec2(38.0, 32.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    // Round: control tooltips show when the pointer rests still for about one second.
    style.interaction.tooltip_delay = 1.0;
    style.text_styles = [
        // Text scale (Round 15): about 15 percent larger across the app for readability.
        (TextStyle::Heading, FontId::new(25.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
    ]
    .into();
    ctx.set_style(style);
}

pub fn h1(text: impl Into<String>) -> RichText {
    RichText::new(text).size(26.0).strong().color(TEXT)
}

pub fn h2(text: impl Into<String>) -> RichText {
    RichText::new(text).size(18.0).strong().color(TEXT)
}

pub fn h3(text: impl Into<String>) -> RichText {
    RichText::new(text).size(15.0).strong().color(TEXT)
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).color(TEXT_DIM)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(MUTED)
}

pub fn label(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(MUTED).strong()
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(TEXT_DIM).monospace()
}

pub fn accent_text(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).strong().color(ACCENT)
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(32, 32, 32)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(20))
}

pub fn soft_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(20, 20, 20))
        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::same(12))
}

pub fn banner_frame(color: Color32) -> egui::Frame {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 16);
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
}

pub fn rgb_color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}
