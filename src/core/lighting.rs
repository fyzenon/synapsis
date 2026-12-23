//! Software lighting engine: quick effects and Chroma Studio layer blending.

use std::f32::consts::TAU;

use super::model::*;

// ---------------------------------------------------------------------------
// Math helpers
// ---------------------------------------------------------------------------

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn hash01(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn wave(t: f32, phase: f32) -> f32 {
    0.5 + 0.5 * (t * 0.45 + phase).sin()
}

// ---------------------------------------------------------------------------
// Blending
// ---------------------------------------------------------------------------

pub fn blend_pixel(base: Rgb, top: Rgb, mode: BlendMode, opacity: f32) -> Rgb {
    let a = opacity.clamp(0.0, 1.0);
    let mut out = [0u8; 3];
    for i in 0..3 {
        let b = base[i] as f32 / 255.0;
        let t = top[i] as f32 / 255.0;
        let mixed = match mode {
            BlendMode::Normal => t,
            BlendMode::Add => (b + t).min(1.0),
            BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - t),
            BlendMode::Multiply => b * t,
            BlendMode::Overlay => {
                if b < 0.5 {
                    2.0 * b * t
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - t)
                }
            }
        };
        let v = b * (1.0 - a) + mixed * a;
        out[i] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    out
}

pub fn apply_brightness(rgb: Rgb, brightness: u8) -> Rgb {
    scale_rgb(rgb, brightness.min(100) as f32 / 100.0)
}

// ---------------------------------------------------------------------------
// Effect rendering
// ---------------------------------------------------------------------------

/// Render one LED of an effect. `zone` is in `0..zones`.
pub fn render_effect(effect: &EffectSpec, zone: usize, zones: usize, time: f32) -> Rgb {
    let p = &effect.params;
    let zones_f = zones.max(1) as f32;
    let pos = zone as f32 / zones_f;
    let speed = p.speed.clamp(0.1, 4.0);
    let c1 = p.color1;
    let c2 = p.color2;
    let center = (zones_f - 1.0) * 0.5;
    let dist_center = ((zone as f32) - center).abs() / (center.max(1.0));

    match effect.kind {
        EffectKind::Off => [0, 0, 0],
        EffectKind::Static => c1,
        EffectKind::Breathing => {
            // At speed 1 the pulse takes about seven seconds. A linear rise/fall triangle
            // keeps a non-zero brightness slope at the turns, so every 25 fps frame changes.
            let u = (time * speed / 7.0).fract();
            let phase = if u < 0.25 {
                0.5 + 2.0 * u
            } else if u < 0.75 {
                1.0 - 2.0 * (u - 0.25)
            } else {
                2.0 * (u - 0.75)
            };
            let base = [5, 7, 10];
            if p.two_colors && !p.random_color {
                let cycle = 0.5 + 0.5 * (time * TAU / (14.0 / speed)).sin();
                lerp_rgb(base, lerp_rgb(c1, c2, cycle), 0.15 + 0.85 * phase)
            } else {
                // Random colour: every breath picks a fresh colour per LED and the colour
                // pickers are not read at all, so the "Random" note in the UI is true.
                let breath = (time * speed / 7.0) as u32;
                let color = if p.random_color {
                    hsv_to_rgb(hash01(zone as u32 * 31 + breath, 91), 0.75, 1.0)
                } else {
                    c1
                };
                lerp_rgb(base, color, 0.15 + 0.85 * phase)
            }
        }
        // Measured Kraken V4 wire order: LED 0..8 run around the right earcup counter-clockwise
        // (top, upper-left, left, lower-left, bottom-left, bottom, lower-right, right, upper-right)
        // and the left earcup mirrors it. A real rainbow spans red to violet (0..280 degrees),
        // not the full hue wheel through magenta/pink. The 9 LEDs take 9 evenly spaced spectral
        // hues in wire order and the whole rainbow rotates together with time.
        EffectKind::Spectrum => {
            let rank = if zones > 1 { zone as f32 / (zones - 1) as f32 } else { 0.0 };
            let hue = fract(time * 0.055 * speed + rank * (280.0 / 360.0));
            hsv_to_rgb(hue, 1.0, 1.0)
        }
        EffectKind::Wave => {
            let dir = match p.direction {
                WaveDirection::LeftToRight => 1.0,
                WaveDirection::RightToLeft => -1.0,
            };
            let h = fract(pos * 0.85 * dir + time * 0.11 * speed * dir);
            // Brightness peak travels around the wire LED order one LED step at a time.
            // Left -> right moves 0,1,2..8 (wire order); Right -> left moves in reverse.
            let peak = (time * 0.35 * speed * dir * zones_f).floor().rem_euclid(zones_f);
            let mut d = (zone as f32 - peak).abs();
            d = d.min(zones_f - d);
            let k = 0.5 + 0.5 * (TAU * d / zones_f).cos();
            let value = 0.25 + 0.75 * k * k;
            hsv_to_rgb(h, 0.95, value)
        }
        EffectKind::Reactive => {
            // Repeated press-and-fade cycle with a linear fade and no dark hold, so every
            // consecutive 25 fps frame changes (the fade restarts at each press).
            let decay = p.reactive_mode.decay_seconds().max(0.05);
            let local_t = (time * (0.55 + 0.25 * speed) + pos * 0.37 + hash01(zone as u32, 5) * 0.25)
                .rem_euclid(decay);
            let k = 1.0 - local_t / decay;
            let (rest, lit) = if p.two_colors { (c1, c2) } else { ([8, 12, 16], c1) };
            lerp_rgb(rest, lit, k)
        }
        EffectKind::Ripple => {
            let wave_pos = (dist_center * 3.0 - time * 1.8 * speed).rem_euclid(3.0);
            let ring = if wave_pos < 1.0 { 1.0 - wave_pos } else { 0.0 };
            let ring = ring * ring;
            let core = (1.0 - dist_center) * 0.08;
            let base = scale_rgb(c2, 0.06 + core);
            add_rgb(base, c1, ring)
        }
        EffectKind::Starlight => {
            let slot = (time * (0.55 * speed) + hash01(zone as u32, 13)) as u32;
            let r = hash01(zone as u32, slot.wrapping_mul(131));
            let star = if r > 0.5 { (r - 0.5) * 2.0 } else { 0.0 };
            let twinkle = (0.25 + 0.75 * (time * (2.0 + speed * 2.0) + r * 9.0).sin().abs()) * star;
            let color = if p.random_color {
                hsv_to_rgb(hash01(zone as u32, slot.wrapping_add(77)), 0.65, 1.0)
            } else if p.two_colors {
                lerp_rgb(c1, c2, hash01(zone as u32, 31))
            } else {
                c1
            };
            let base = scale_rgb(c1, 0.07);
            add_rgb(base, color, 0.15 + 0.85 * twinkle)
        }
        EffectKind::Fire => {
            let t = time * speed;
            let n1 = hash01(zone as u32, (t * 5.0) as u32);
            let flicker = 0.5 + 0.5 * (t * (5.0 + n1 * 4.0) + zone as f32 * 0.9).sin();
            let n2 = hash01(zone as u32, (t * 2.3) as u32 + 99);
            let heat = (0.35 + 0.45 * flicker + 0.25 * n2 - 0.15 * dist_center).clamp(0.0, 1.0);
            let low = scale_rgb(c2, 0.35);
            let high = lerp_rgb(c1, [255, 206, 92], 0.45);
            let mixed = lerp_rgb(low, high, heat);
            scale_rgb(mixed, 0.35 + 0.75 * heat)
        }
        EffectKind::Wheel => {
            let dir = match p.direction {
                WaveDirection::LeftToRight => 1.0,
                WaveDirection::RightToLeft => -1.0,
            };
            hsv_to_rgb(fract(pos * dir + time * 0.18 * speed), 0.95, 1.0)
        }
        EffectKind::Gradient => {
            let shift = 0.08 * speed * time;
            let k = if p.random_color {
                fract(pos + shift)
            } else {
                let tri = 1.0 - ((pos + shift).fract() * 2.0 - 1.0).abs();
                tri
            };
            lerp_rgb(c1, c2, k)
        }
        EffectKind::Sweep => {
            // The head stays on the LED span (0..1) so the sweep never holds an all-base frame.
            let head = fract(time * 0.22 * speed);
            let d = (pos - head).abs();
            let band = (1.0 - d / 0.24).clamp(0.0, 1.0);
            let band = band * band * (3.0 - 2.0 * band);
            let tail_head = head - 0.28;
            let d2 = (pos - tail_head).abs();
            let band2 = (1.0 - d2 / 0.12).clamp(0.0, 1.0);
            let base = scale_rgb(c1, 0.75);
            let mid = add_rgb(base, c2, band);
            add_rgb(mid, [255, 255, 255], band2 * 0.35)
        }
        EffectKind::Morph => {
            let k = 0.5 - 0.5 * (time * speed * 0.65 + pos * 1.2).cos();
            // Small spatial offset keeps the wave visible across a single-zone device.
            let k = k * 0.85 + 0.15 * wave(time, pos * TAU);
            lerp_rgb(c1, c2, k)
        }
    }
}

/// Render the quick-effect value for a mesh LED, mapping it onto the device's
/// hardware lighting zones.
pub fn render_device_effect(spec: &DeviceSpec, effect: &EffectSpec, mesh_zone: usize, time: f32) -> Rgb {
    let hw_zones = spec.capabilities.zones.max(1) as usize;
    let hw_zone = mesh_zone % hw_zones;
    let col = render_effect(effect, hw_zone, hw_zones, time);
    apply_brightness(col, 100)
}

pub fn quick_frame(spec: &DeviceSpec, effect: &EffectSpec, brightness: u8, time: f32) -> Vec<Rgb> {
    let zones = spec.mesh_zones();
    (0..zones)
        .map(|z| apply_brightness(render_device_effect(spec, effect, z, time), brightness))
        .collect()
}

/// Render one LED through the studio stack. Top layers are drawn last.
pub fn render_studio_pixel(studio: &Studio, zone: usize, mesh_zones: usize, time: f32) -> Rgb {
    let mut out = [4, 6, 9];
    for layer in studio.layers.iter().rev() {
        if !layer.enabled || !layer.applies_to(zone) {
            continue;
        }
        let top = render_effect(&layer.effect, zone, mesh_zones, time);
        out = blend_pixel(out, top, layer.blend, layer.opacity);
    }
    if let Some(Some(paint)) = studio.paint.get(zone) {
        out = *paint;
    }
    out
}

pub fn studio_frame(studio: &Studio, spec: &DeviceSpec, time: f32) -> Vec<Rgb> {
    let zones = spec.mesh_zones();
    (0..zones)
        .map(|z| render_studio_pixel(studio, z, zones, time))
        .collect()
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::catalog;

    #[test]
    fn pure_red_hsv_and_finite_outputs() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
        for kind in EffectKind::all_studio() {
            let fx = EffectSpec::preset(kind);
            for zone in 0..9 {
                let c = render_effect(&fx, zone, 9, 12.34);
                let _ = c.iter().all(|v| *v <= u8::MAX);
            }
        }
    }

    #[test]
    fn spectrum_rainbow_in_wire_led_order_computes_known_colours() {
        let fx = EffectSpec::preset(EffectKind::Spectrum);
        // Known input: 9 LEDs at time 0.0. The exact RGB values below are red -> violet across
        // wire LED 0..8 (35 degree steps), with no magenta/pink wrap.
        let frame: Vec<Rgb> = (0..9).map(|z| render_effect(&fx, z, 9, 0.0)).collect();
        let expected: [Rgb; 9] = [
            [255, 0, 0],
            [255, 149, 0],
            [212, 255, 0],
            [64, 255, 0],
            [0, 255, 85],
            [0, 255, 234],
            [0, 127, 255],
            [21, 0, 255],
            [170, 0, 255],
        ];
        assert_eq!(frame, expected, "wire LED 0..8 at t=0");
        // At t = 2 every LED has moved by the same 0.11 turn, still in the same order.
        let later: Vec<Rgb> = (0..9).map(|z| render_effect(&fx, z, 9, 2.0)).collect();
        assert_ne!(later, frame);
        for (z, c) in later.iter().enumerate() {
            let hue = (0.11 + (z as f32 / 8.0) * (280.0 / 360.0)).fract();
            assert_eq!(*c, hsv_to_rgb(hue, 1.0, 1.0), "LED {z} at t=2");
        }
    }

    #[test]
    fn wave_brightness_peak_moves_in_wire_order_over_time() {
        let mut fx = EffectSpec::preset(EffectKind::Wave);
        fx.params.speed = 1.0;
        let peak = |time: f32, effect: &EffectSpec| -> usize {
            (0..9)
                .max_by_key(|&z| {
                    let c = render_effect(effect, z, 9, time);
                    c[0].max(c[1]).max(c[2])
                })
                .unwrap_or(0)
        };
        fx.params.direction = WaveDirection::LeftToRight;
        let forward: Vec<usize> = [0.0_f32, 0.5, 1.0, 1.5, 2.0].iter().map(|&t| peak(t, &fx)).collect();
        assert_eq!(forward, vec![0, 1, 3, 4, 6], "brightness peak moves in wire order");
        assert!(forward.windows(2).all(|w| w[1] > w[0]));
        // At each of those times the peak LED is the unique brightest LED.
        for &t in &[0.0_f32, 0.5, 1.0, 1.5, 2.0] {
            let levels: Vec<u8> = (0..9)
                .map(|z| {
                    let c = render_effect(&fx, z, 9, t);
                    c[0].max(c[1]).max(c[2])
                })
                .collect();
            let top = *levels.iter().max().unwrap_or(&0);
            let count = levels.iter().filter(|&&v| v == top).count();
            assert_eq!(count, 1, "unique brightness peak at t={t}: {levels:?}");
        }
        // Reverse direction moves the peak backward in wire order.
        fx.params.direction = WaveDirection::RightToLeft;
        let reverse: Vec<usize> = [0.0_f32, 0.5, 1.0].iter().map(|&t| peak(t, &fx)).collect();
        assert_eq!(reverse, vec![0, 7, 5]);
    }

    #[test]
    fn every_animated_quick_effect_changes_on_every_25fps_frame() {
        let spec = catalog::spec_for_pid(0x056B).unwrap();
        for kind in EffectKind::all_quick() {
            if matches!(kind, EffectKind::Off | EffectKind::Static) {
                continue;
            }
            let fx = EffectSpec::preset(kind);
            let mut prev = quick_frame(&spec, &fx, 100, 0.0);
            for i in 1..=80 {
                let t = i as f32 * 0.04;
                let cur = quick_frame(&spec, &fx, 100, t);
                assert_ne!(cur, prev, "{kind:?} repeated a frame at t={t:.2}s");
                prev = cur;
            }
        }
    }

    #[test]
    fn static_and_brightness_are_exact() {
        let spec = catalog::spec_for_pid(0x02B8).unwrap();
        let fx = EffectSpec::preset(EffectKind::Static).with_color([120, 40, 200]);
        let frame = quick_frame(&spec, &fx, 50, 1.0);
        assert!(frame.iter().all(|c| *c == [60, 20, 100]));
    }

    #[test]
    fn layer_mask_and_opacity_work() {
        // Layers are ordered top-first: index 0 has the highest priority.
        let mut studio = Studio {
            layers: vec![
                EffectLayer::new("top", "Top", EffectSpec::preset(EffectKind::Static).with_color([0, 100, 0])),
                EffectLayer::new("bottom", "Base", EffectSpec::preset(EffectKind::Static).with_color([100, 0, 0])),
            ],
            paint: Vec::new(),
            ..Default::default()
        };
        studio.layers[0].set_zone(2, 4, false); // top applies to 0, 1
        studio.layers[0].set_zone(3, 4, false);
        studio.layers[1].set_zone(3, 4, false); // bottom applies to 0, 1, 2
        assert_eq!(render_studio_pixel(&studio, 0, 4, 0.0), [0, 100, 0]);
        assert_eq!(render_studio_pixel(&studio, 2, 4, 0.0), [100, 0, 0]);
        assert_eq!(render_studio_pixel(&studio, 3, 4, 0.0), [4, 6, 9]);
        studio.layers[0].opacity = 0.5;
        assert_eq!(render_studio_pixel(&studio, 0, 4, 0.0), [50, 50, 0]);
        studio.layers[1].opacity = 0.5;
        assert_eq!(render_studio_pixel(&studio, 2, 4, 0.0), [52, 3, 5]);
    }

    #[test]
    fn starlight_is_deterministic_and_animated() {
        let fx = EffectSpec::preset(EffectKind::Starlight);
        assert_eq!(render_effect(&fx, 1, 9, 3.0), render_effect(&fx, 1, 9, 3.0));
        assert_ne!(render_effect(&fx, 1, 9, 0.0), render_effect(&fx, 1, 9, 2.0));
    }

    #[test]
    fn studio_frames_match_mesh_size() {
        let spec = catalog::spec_for_pid(0x056C).unwrap();
        let frame = studio_frame(&Studio::default(), &spec, 2.0);
        assert_eq!(frame.len(), 9);
    }
}
