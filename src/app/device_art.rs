//! Device pictures for the Devices cards.
//!
//! One small set of clean vector pictures, one per device type (keyboard, mouse, headset,
//! mouse dock or charging dock, mouse pad, microphone, speaker, and one plain generic device
//! for anything else or an unknown type). Every picture is drawn with the egui painter, so
//! it is bundled in the exe, needs no network, stays sharp at card size and follows the
//! active theme (dark or light, every Theme Design). The current lighting effect colours
//! feed the render: the keyboard backlight, the mouse logo glow and the headset rings use
//! the same live preview colours as the rest of the card.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Vec2};

use super::theme::*;
use crate::core::model::*;

/// Generic device-type pictures. There is no picture per model: a device shows the picture
/// of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PictureKind {
    Keyboard,
    Mouse,
    Headset,
    Dock,
    Mousepad,
    Microphone,
    Speaker,
    Generic,
}

/// Pick the generic type picture for a device from its category (and layout fallback).
pub(crate) fn picture_kind(spec: &DeviceSpec) -> PictureKind {
    match spec.category {
        DeviceCategory::Keyboard | DeviceCategory::Keypad => PictureKind::Keyboard,
        DeviceCategory::Mouse => PictureKind::Mouse,
        DeviceCategory::Headset => PictureKind::Headset,
        DeviceCategory::Mousepad => PictureKind::Mousepad,
        DeviceCategory::Microphone => PictureKind::Microphone,
        DeviceCategory::Speaker => PictureKind::Speaker,
        DeviceCategory::Accessory => PictureKind::Dock,
        _ => match spec.layout {
            LayoutKind::Keyboard => PictureKind::Keyboard,
            LayoutKind::Mouse => PictureKind::Mouse,
            LayoutKind::HeadsetRing => PictureKind::Headset,
            LayoutKind::Mousepad => PictureKind::Mousepad,
            LayoutKind::Speaker => PictureKind::Speaker,
            _ => PictureKind::Generic,
        },
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn luma(c: Rgb) -> u16 {
    c[0] as u16 + c[1] as u16 + c[2] as u16
}

/// Representative preview colour: the brightest LED colour in the frame, or a neutral tone
/// for a dark or unlit frame.
fn preview_colour(colors: &[Rgb]) -> Color32 {
    let best = colors.iter().copied().max_by_key(|c| luma(*c)).unwrap_or([0, 0, 0]);
    if luma(best) < 36 {
        mix(mesh_backplate(), muted_fg(), 0.7)
    } else {
        Color32::from_rgb(best[0], best[1], best[2])
    }
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

struct Body {
    fill: Color32,
    hi: Color32,
    lo: Color32,
    line: Color32,
}

fn body() -> Body {
    Body {
        fill: Color32::from_rgb(30, 33, 39),
        hi: Color32::from_rgb(46, 50, 58),
        lo: Color32::from_rgb(15, 17, 21),
        line: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    }
}

fn rr(p: &egui::Painter, rect: Rect, r: f32, fill: Color32, stroke: Option<(f32, Color32)>) {
    let cr = CornerRadius::same(r.max(0.0) as u8);
    p.rect_filled(rect, cr, fill);
    if let Some((w, c)) = stroke {
        p.rect_stroke(rect, cr, Stroke::new(w, c), StrokeKind::Inside);
    }
}

fn paint_keyboard(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let design = Vec2::new(100.0, 36.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let board = Rect::from_min_size(origin, size);
    let glow = preview_colour(colors);
    rr(p, board.expand(2.0), 5.0, alpha(glow, 34), None);
    rr(p, board, 4.0, Color32::from_rgb(20, 22, 27), Some((1.0, alpha(b.hi, 120))));
    let pad = 1.6 * s;
    let inner = board.shrink(pad);
    let rows: [&[f32]; 5] = [
        &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        &[1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.5],
        &[1.8, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.2],
        &[2.3, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.7],
        &[1.4, 1.4, 6.2, 1.4, 1.4],
    ];
    let gap_units = 0.16;
    let row_h = inner.height() / rows.len() as f32;
    let key_gap = gap_units * s;
    let mut idx = 0usize;
    for (ri, widths) in rows.iter().enumerate() {
        // Stretch each row's units to the same inner width so the board reads as a real layout.
        let units: f32 = widths.iter().sum::<f32>() + gap_units * (widths.len() - 1) as f32;
        let unit = inner.width() / units;
        let y = inner.top() + ri as f32 * row_h + key_gap * 0.5;
        let h = row_h - key_gap;
        let mut x = inner.left();
        for w in widths.iter() {
            let kw = w * unit;
            let kr = Rect::from_min_size(Pos2::new(x, y), Vec2::new((kw - key_gap).max(1.0), h.max(1.0)));
            let col = if colors.is_empty() { [0, 0, 0] } else { colors[idx % colors.len()] };
            idx += 1;
            let radius = (h * 0.22).clamp(1.0, 3.0);
            if luma(col) > 30 {
                rr(p, kr.expand(0.8), radius + 1.0, alpha(rgb(col), 44), None);
                rr(p, kr, radius, mix(Color32::from_rgb(26, 29, 35), rgb(col), 0.78), Some((0.6, alpha(Color32::BLACK, 140))));
            } else {
                rr(p, kr, radius, Color32::from_rgb(34, 37, 44), Some((0.6, alpha(Color32::BLACK, 150))));
            }
            x += kw;
        }
    }
}

fn paint_mouse(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let design = Vec2::new(60.0, 100.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    let glow = preview_colour(colors);
    // Cable and body outline, then the body fill.
    let cable = [pos(30.0, 16.0), pos(29.0, 8.0), pos(24.0, 3.0), pos(16.0, 1.5)];
    p.add(Shape::line(cable.to_vec(), Stroke::new((2.2 * s).max(1.4), Color32::from_rgb(18, 20, 24))));
    rr(p, Rect::from_min_max(pos(6.0, 12.0), pos(54.0, 96.0)), 22.0 * s, b.line, None);
    rr(p, Rect::from_min_max(pos(8.0, 14.0), pos(52.0, 94.0)), 21.0 * s, b.fill, None);
    // Left and right buttons with a centre split.
    rr(p, Rect::from_min_max(pos(10.0, 16.0), pos(29.6, 46.0)), 9.0 * s, b.hi, Some((0.8, b.line)));
    rr(p, Rect::from_min_max(pos(30.4, 16.0), pos(50.0, 46.0)), 9.0 * s, b.hi, Some((0.8, b.line)));
    // Scroll wheel with notches.
    let wheel = Rect::from_min_max(pos(26.6, 22.0), pos(33.4, 39.0));
    rr(p, wheel.expand(0.8), 3.5 * s, b.lo, None);
    rr(p, wheel, 3.0 * s, Color32::from_rgb(58, 63, 72), Some((0.8, b.line)));
    for i in 0..4 {
        let y = 25.0 + i as f32 * 3.4;
        p.line_segment([pos(28.0, y), pos(32.0, y)], Stroke::new((0.9 * s).max(0.8), Color32::from_rgb(126, 134, 148)));
    }
    // Two DPI buttons behind the wheel.
    rr(p, Rect::from_min_max(pos(27.8, 42.0), pos(32.2, 45.2)), 1.4 * s, b.lo, Some((0.6, alpha(b.hi, 200))));
    rr(p, Rect::from_min_max(pos(27.8, 46.4), pos(32.2, 49.6)), 1.4 * s, b.lo, Some((0.6, alpha(b.hi, 200))));
    // Side buttons on the thumb rest.
    for i in 0..3 {
        let y = 55.0 + i as f32 * 7.0;
        rr(p, Rect::from_min_max(pos(6.8, y), pos(11.0, y + 5.0)), 1.6 * s, b.lo, Some((0.6, alpha(b.hi, 190))));
    }
    // Glowing logo on the palm rest: an open ring with a bar (a G-like mark).
    let c = pos(30.0, 73.0);
    let r = 7.2 * s;
    p.circle_stroke(c, r + 2.0 * s, Stroke::new(4.0 * s, alpha(glow, 46)));
    let mut pts = Vec::new();
    for i in 0..=28 {
        let ang = (45.0 + 270.0 * i as f32 / 28.0).to_radians();
        pts.push(Pos2::new(c.x + r * ang.cos(), c.y + r * ang.sin()));
    }
    p.add(Shape::line(pts, Stroke::new((1.9 * s).max(1.2), glow)));
    p.line_segment([Pos2::new(c.x + r * 0.15, c.y), Pos2::new(c.x + r, c.y)], Stroke::new((1.9 * s).max(1.2), glow));
    // Soft body edge highlight.
    rr(p, Rect::from_min_max(pos(8.0, 14.0), pos(52.0, 94.0)), 21.0 * s, Color32::TRANSPARENT, Some((1.0, alpha(Color32::WHITE, if light() { 70 } else { 26 }))));
}

fn paint_headset(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let design = Vec2::new(100.0, 100.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    let glow_a = preview_colour(colors);
    let glow_b = colors.get(4).map(|c| if luma(*c) < 24 { glow_a } else { rgb(*c) }).unwrap_or(glow_a);
    // Headband arc.
    let mut band = Vec::new();
    for i in 0..=36 {
        let ang = (180.0 + 180.0 * i as f32 / 36.0).to_radians();
        band.push(Pos2::new(pos(50.0, 52.0).x + 33.0 * s * ang.cos(), pos(50.0, 52.0).y + 39.0 * s * ang.sin()));
    }
    p.add(Shape::line(band.clone(), Stroke::new((7.4 * s).max(2.0), b.line)));
    p.add(Shape::line(band.clone(), Stroke::new((5.6 * s).max(1.6), b.fill)));
    let mut pad = Vec::new();
    for i in 0..=30 {
        let ang = (200.0 + 140.0 * i as f32 / 30.0).to_radians();
        pad.push(Pos2::new(pos(50.0, 52.0).x + 33.0 * s * ang.cos(), pos(50.0, 52.0).y + 39.0 * s * ang.sin()));
    }
    p.add(Shape::line(pad, Stroke::new((2.0 * s).max(1.0), b.hi)));
    // Yokes and earcups.
    rr(p, Rect::from_min_max(pos(16.0, 46.0), pos(32.0, 54.0)), 3.0 * s, b.fill, Some((0.8, b.line)));
    rr(p, Rect::from_min_max(pos(68.0, 46.0), pos(84.0, 54.0)), 3.0 * s, b.fill, Some((0.8, b.line)));
    for (x0, glow) in [(10.0, glow_a), (62.0, glow_b)] {
        let cup = Rect::from_min_max(pos(x0, 50.0), pos(x0 + 28.0, 94.0));
        rr(p, cup.expand(1.2), 12.0 * s, b.line, None);
        rr(p, cup, 11.0 * s, b.fill, None);
        let face = cup.shrink(3.6 * s);
        rr(p, face.expand(1.6 * s), 8.0 * s, alpha(glow, 46), None);
        rr(p, face, 8.0 * s, Color32::from_rgb(14, 16, 20), None);
        rr(p, face.expand(0.4 * s), 8.0 * s, Color32::TRANSPARENT, Some(((2.0 * s).max(1.2), glow)));
        rr(p, face.shrink(3.2 * s), 5.5 * s, alpha(glow, 26), None);
    }
    // Boom microphone from the left earcup.
    let boom = [pos(22.0, 91.0), pos(17.0, 97.0), pos(24.0, 100.0), pos(40.0, 100.0)];
    p.add(Shape::line(boom.to_vec(), Stroke::new((2.4 * s).max(1.4), Color32::from_rgb(18, 20, 24))));
    rr(p, Rect::from_min_max(pos(39.0, 97.6), pos(47.0, 100.0)), 1.6 * s, Color32::from_rgb(48, 52, 60), Some((0.6, b.line)));
}

fn paint_dock(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let glow = preview_colour(colors);
    let design = Vec2::new(100.0, 70.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    // Upright back rest and base plate.
    rr(p, Rect::from_min_max(pos(34.0, 10.0), pos(66.0, 52.0)), 7.0 * s, b.line, None);
    rr(p, Rect::from_min_max(pos(35.5, 11.5), pos(64.5, 50.5)), 6.0 * s, b.fill, None);
    rr(p, Rect::from_min_max(pos(40.0, 17.0), pos(60.0, 44.0)), 4.0 * s, Color32::from_rgb(17, 19, 24), Some((0.8, alpha(b.hi, 170))));
    // Device cradle silhouette on the rest.
    rr(p, Rect::from_min_max(pos(43.0, 22.0), pos(57.0, 42.0)), 5.5 * s, b.hi, Some((0.8, b.line)));
    // Base with rounded front and a glowing charge strip.
    rr(p, Rect::from_min_max(pos(14.0, 44.0), pos(86.0, 64.0)), 8.0 * s, b.line, None);
    rr(p, Rect::from_min_max(pos(15.5, 45.5), pos(84.5, 62.5)), 7.0 * s, b.fill, None);
    rr(p, Rect::from_min_max(pos(24.0, 56.0), pos(76.0, 58.2)), 1.1 * s, alpha(glow, 60), None);
    rr(p, Rect::from_min_max(pos(26.0, 56.5), pos(74.0, 57.7)), 0.8 * s, alpha(glow, 215), None);
    // Charge LED.
    p.circle_filled(pos(50.0, 51.5), 3.6 * s, alpha(glow, 52));
    p.circle_filled(pos(50.0, 51.5), 1.8 * s, glow);
}

fn paint_mousepad(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let glow = preview_colour(colors);
    let design = Vec2::new(100.0, 70.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let mat = Rect::from_min_size(origin + Vec2::new(6.0 * s, 12.0 * s), Vec2::new(88.0 * s, 46.0 * s));
    rr(p, mat.expand(2.0 * s), 8.0 * s, alpha(glow, 38), None);
    rr(p, mat.expand(1.2 * s), 8.0 * s, b.line, None);
    rr(p, mat, 7.0 * s, Color32::from_rgb(28, 31, 37), None);
    rr(p, mat.shrink(3.0 * s), 5.0 * s, Color32::from_rgb(22, 24, 29), None);
    // Glowing stitched edge strip.
    rr(p, mat.shrink(1.6 * s), 6.0 * s, Color32::TRANSPARENT, Some(((1.8 * s).max(1.1), glow)));
    // Track dots to read as a cloth surface.
    for i in 0..7 {
        let x = 20.0 + i as f32 * 10.0;
        for j in 0..3 {
            let y = 24.0 + j as f32 * 10.0;
            p.circle_filled(
                Pos2::new(origin.x + x * s, origin.y + y * s),
                (0.7 * s).max(0.6),
                alpha(Color32::from_rgb(150, 160, 175), 46),
            );
        }
    }
}

fn paint_microphone(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let glow = preview_colour(colors);
    let design = Vec2::new(60.0, 100.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    // Stand stem and base.
    rr(p, Rect::from_min_max(pos(27.5, 60.0), pos(32.5, 88.0)), 2.4 * s, b.lo, Some((0.6, b.line)));
    rr(p, Rect::from_min_max(pos(14.0, 84.0), pos(46.0, 92.0)), 4.0 * s, b.fill, Some((0.8, b.line)));
    // Microphone body and capsule grille.
    rr(p, Rect::from_min_max(pos(20.0, 54.0), pos(40.0, 68.0)), 5.0 * s, b.fill, Some((0.8, b.line)));
    let cap = Rect::from_min_max(pos(17.0, 8.0), pos(43.0, 56.0));
    rr(p, cap.expand(1.5 * s), 13.0 * s, alpha(glow, 46), None);
    rr(p, cap, 12.0 * s, b.fill, Some((0.9 * s, b.line)));
    let grille = cap.shrink(3.2 * s);
    rr(p, grille, 9.0 * s, Color32::from_rgb(17, 19, 24), Some(((1.6 * s).max(1.1), glow)));
    for i in 0..8 {
        let y = grille.top() + (i as f32 + 1.0) * grille.height() / 9.0;
        p.line_segment(
            [Pos2::new(grille.left() + 4.0 * s, y), Pos2::new(grille.right() - 4.0 * s, y)],
            Stroke::new((1.0 * s).max(0.8), Color32::from_rgb(70, 76, 88)),
        );
    }
    // Glow ring on the body.
    rr(p, Rect::from_min_max(pos(21.5, 55.5), pos(38.5, 66.5)), 3.6 * s, Color32::TRANSPARENT, Some(((1.5 * s).max(1.0), glow)));
}

fn paint_speaker(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let glow = preview_colour(colors);
    let design = Vec2::new(70.0, 100.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    let cab = Rect::from_min_max(pos(10.0, 6.0), pos(60.0, 94.0));
    rr(p, cab.expand(1.4 * s), 8.0 * s, b.line, None);
    rr(p, cab, 7.0 * s, b.fill, None);
    // Two speaker cones with glowing rims.
    for (cy, r) in [(32.0, 16.0), (64.0, 11.5)] {
        let c = pos(35.0, cy);
        p.circle_filled(c, (r + 2.2) * s, alpha(glow, 44));
        p.circle_filled(c, r * s, Color32::from_rgb(17, 19, 24));
        p.circle_stroke(c, r * s, Stroke::new((1.8 * s).max(1.1), glow));
        p.circle_filled(c, (r * 0.42) * s, b.hi);
        p.circle_filled(c, (r * 0.18) * s, b.lo);
    }
    // Status light.
    p.circle_filled(pos(35.0, 85.0), 2.6 * s, alpha(glow, 70));
    p.circle_filled(pos(35.0, 85.0), 1.3 * s, glow);
}

fn paint_generic(p: &egui::Painter, area: Rect, colors: &[Rgb]) {
    let b = body();
    let glow = preview_colour(colors);
    let design = Vec2::new(70.0, 80.0);
    let s = (area.width() / design.x).min(area.height() / design.y);
    let size = design * s;
    let origin = area.center() - size / 2.0;
    let pos = |x: f32, y: f32| Pos2::new(origin.x + x * s, origin.y + y * s);
    let shell = Rect::from_min_max(pos(14.0, 6.0), pos(56.0, 74.0));
    rr(p, shell.expand(1.4 * s), 10.0 * s, b.line, None);
    rr(p, shell, 9.0 * s, b.fill, None);
    let face = Rect::from_min_max(pos(19.0, 11.0), pos(51.0, 62.0));
    rr(p, face, 6.0 * s, Color32::from_rgb(16, 18, 23), Some((0.8, alpha(b.hi, 150))));
    // Glowing status ring in the middle of the device face.
    let c = pos(35.0, 35.0);
    let r = 11.0 * s;
    p.circle_stroke(c, r + 2.0 * s, Stroke::new(4.0 * s, alpha(glow, 44)));
    p.circle_stroke(c, r, Stroke::new((2.0 * s).max(1.2), glow));
    p.circle_filled(c, 3.0 * s, alpha(glow, 150));
    // Power light on the bottom edge.
    p.circle_filled(pos(35.0, 68.0), 3.0 * s, alpha(glow, 60));
    p.circle_filled(pos(35.0, 68.0), 1.5 * s, glow);
}

/// Draw the generic type picture for `spec` in `size`, using the live effect preview colours.
pub fn device_picture(ui: &mut egui::Ui, spec: &DeviceSpec, colors: &[Rgb], size: Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let radius = CornerRadius::same(card_radius().saturating_add(4));
    painter.rect_filled(rect, radius, mesh_backplate());
    let edge = if light() { alpha(border(), 150) } else { alpha(border(), 200) };
    painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    let area = rect.shrink2(Vec2::new(10.0, 10.0));
    let kind = picture_kind(spec);
    let label = match kind {
        PictureKind::Keyboard => "keyboard",
        PictureKind::Mouse => "mouse",
        PictureKind::Headset => "headset",
        PictureKind::Dock => "dock",
        PictureKind::Mousepad => "mouse pad",
        PictureKind::Microphone => "microphone",
        PictureKind::Speaker => "speaker",
        PictureKind::Generic => "device",
    };
    match kind {
        PictureKind::Keyboard => paint_keyboard(&painter, area, colors),
        PictureKind::Mouse => paint_mouse(&painter, area, colors),
        PictureKind::Headset => paint_headset(&painter, area, colors),
        PictureKind::Dock => paint_dock(&painter, area, colors),
        PictureKind::Mousepad => paint_mousepad(&painter, area, colors),
        PictureKind::Microphone => paint_microphone(&painter, area, colors),
        PictureKind::Speaker => paint_speaker(&painter, area, colors),
        PictureKind::Generic => paint_generic(&painter, area, colors),
    }
    resp.on_hover_text(format!(
        "{} {label} picture drawn in code (bundled in the exe). The lighting accents use the current effect colours.",
        spec.category.label()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(brand: Brand, pid: u16, category: DeviceCategory, layout: LayoutKind) -> DeviceSpec {
        DeviceSpec {
            pid,
            name: "test".into(),
            category,
            layout,
            capabilities: Capabilities::default(),
            catalog_source: String::new(),
            brand,
            vendor_id: 0,
        }
    }

    #[test]
    fn generic_pictures_map_by_device_type() {
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x056B, DeviceCategory::Headset, LayoutKind::HeadsetRing)), PictureKind::Headset);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x056C, DeviceCategory::Headset, LayoutKind::HeadsetRing)), PictureKind::Headset);
        assert_eq!(picture_kind(&spec(Brand::Logitech, 0xC08B, DeviceCategory::Mouse, LayoutKind::Mouse)), PictureKind::Mouse);
        assert_eq!(picture_kind(&spec(Brand::RedDragon, 0x5000, DeviceCategory::Keyboard, LayoutKind::Keyboard)), PictureKind::Keyboard);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0C00, DeviceCategory::Mousepad, LayoutKind::Mousepad)), PictureKind::Mousepad);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0F00, DeviceCategory::Accessory, LayoutKind::Generic)), PictureKind::Dock);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0A00, DeviceCategory::Microphone, LayoutKind::Generic)), PictureKind::Microphone);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0B00, DeviceCategory::Speaker, LayoutKind::Speaker)), PictureKind::Speaker);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0C01, DeviceCategory::Other, LayoutKind::Generic)), PictureKind::Generic);
        assert_eq!(picture_kind(&spec(Brand::Razer, 0x0C02, DeviceCategory::Controller, LayoutKind::Controller)), PictureKind::Generic);
    }
}
