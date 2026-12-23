//! Round 19: Chroma Visualizer - audio-reactive lighting.
//!
//! Captures the default Windows playback endpoint with WASAPI loopback (the same
//! Rust loopback capture the clip game sound uses), splits the last few
//! milliseconds into 9 frequency bands, turns the bands into 9 LED colours and
//! pushes one real 64-byte frame to the wired Kraken V4 every 40 ms (25 fps).
//! No audio, no device or a failed HID write stops the visualizer with the reason.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;

pub const VIZ_FPS: u32 = 25;
const BAND_HZ: [f32; 9] = [60.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 12000.0];

/// One 40 ms frame: read fresh loopback PCM, update the bands and push the frame.
pub fn tick(app: &mut SynapsisApp, ctx: &egui::Context, now: Instant) {
    if !app.viz_on {
        return;
    }
    if app.page != super::Page::Visualizer {
        app.stop_visualizer("left the visualizer page");
        return;
    }
    // Round 22: fixed 40 ms frame grid. The UI no longer repaints at 60 fps while
    // the visualizer runs; the tick asks for a repaint exactly when the next frame
    // is due, so 25 fps holds with the replay buffer on too.
    let step = Duration::from_millis(1000 / VIZ_FPS as u64);
    let next = match app.viz_next {
        Some(due) if now < due => {
            ctx.request_repaint_after(due - now);
            return;
        }
        Some(due) if now.duration_since(due) < step * 2 => due + step,
        _ => now + step,
    };
    app.viz_next = Some(next);
    ctx.request_repaint_after(next.saturating_duration_since(now).max(Duration::from_millis(1)));

    let key = if app.viz_target.is_empty() {
        app.lighting_devices().first().map(|d| d.key.clone()).unwrap_or_default()
    } else {
        app.viz_target.clone()
    };
    let Some(dev) = app.device(&key).cloned() else {
        app.viz_error = Some("No Razer lighting device is detected.".into());
        app.stop_visualizer("device missing");
        return;
    };
    let Some(iface) = app.interface_for(&key) else {
        app.viz_error = Some("No HID interface is selected for the headset.".into());
        app.stop_visualizer("no HID interface");
        return;
    };
    // Only the last 2048 frames (16 KB) are analysed: no 384 KB copy per frame.
    let Some(pcm) = app.viz_loop.as_ref().and_then(|lb| lb.snapshot_tail_bytes(2048 * 8)) else {
        app.viz_error = Some("No audio is playing on the default Windows playback endpoint, so there is nothing to react to.".into());
        app.viz_peak *= 0.8;
        app.viz_bands = [0.0; 9];
        return;
    };
    analyze_pcm(&pcm, &mut app.viz_bands, &mut app.viz_peak);
    let zones = dev.spec.mesh_zones().clamp(1, 15);
    let colors: Vec<crate::core::model::Rgb> = (0..zones)
        .map(|z| {
            let band = app.viz_bands[(z * 9 / zones).min(8)];
            let v = (0.10 + band * 1.20).clamp(0.05, 1.0);
            crate::core::lighting::hsv_to_rgb((z as f32 / zones as f32) * 0.82, 0.95, v)
        })
        .collect();
    match app.engine.stream_kraken_frame(&dev.spec, &colors, Some(&iface), &app.data) {
        Ok(_reports) => {
            app.viz_frames += 1;
            app.viz_error = None;
        }
        Err(e) => {
            app.viz_error = Some(format!("Visualizer stopped: {e}"));
            app.engine.log(crate::driver::LogLevel::Warn, format!("Chroma Visualizer stopped: {e}"));
            app.stop_visualizer("HID write failed");
        }
    }
}

/// RMS peak and 9 Goertzel band powers from 32-bit float stereo loopback PCM.
pub fn analyze_pcm(pcm: &[u8], bands: &mut [f32; 9], peak: &mut f32) {
    const FRAME: usize = 8; // 2 channels x 32-bit float
    const N: usize = 2048;
    let frames = pcm.len() / FRAME;
    if frames < 256 {
        *peak *= 0.85;
        for b in bands.iter_mut() {
            *b *= 0.85;
        }
        return;
    }
    let take = frames.min(N);
    let start = frames - take;
    let mut mono = Vec::with_capacity(take);
    let mut sum_sq = 0.0f32;
    for f in start..frames {
        let off = f * FRAME;
        let l = f32::from_le_bytes([pcm[off], pcm[off + 1], pcm[off + 2], pcm[off + 3]]);
        let r = f32::from_le_bytes([pcm[off + 4], pcm[off + 5], pcm[off + 6], pcm[off + 7]]);
        let m = (l + r) * 0.5;
        sum_sq += m * m;
        mono.push(m);
    }
    let rms = (sum_sq / take as f32).sqrt();
    // Loopback PCM is unclipped float; a -6 dBFS sine gives rms about 0.5.
    *peak = (*peak * 0.6 + (rms * 2.5).clamp(0.0, 1.0) * 0.4).max(0.0);
    let sr = 48_000.0f32;
    let n = mono.len() as f32;
    for (bi, hz) in BAND_HZ.iter().enumerate() {
        let w = std::f32::consts::TAU * hz / sr;
        let coeff = 2.0 * w.cos();
        let (mut s0, mut s1, mut s2) = (0.0f32, 0.0f32, 0.0f32);
        for s in &mono {
            s0 = *s + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
        // Normalise to a 0..1 band value; about -20 dBFS in one band reaches 1.
        let mag = (power.sqrt() / n) * 2.0;
        let level = (mag * 14.0).clamp(0.0, 1.0);
        bands[bi] = bands[bi] * 0.55 + level * 0.45;
    }
}

fn start_visualizer(app: &mut SynapsisApp) {
    if app.viz_on {
        return;
    }
    let targets = app.lighting_devices();
    if targets.is_empty() {
        app.viz_error = Some("No Razer lighting device is detected. Connect a Razer device and press Rescan.".into());
        return;
    }
    if app.viz_target.is_empty() || !targets.iter().any(|d| d.key == app.viz_target) {
        app.viz_target = targets[0].key.clone();
    }
    let key = app.viz_target.clone();
    let Some(dev) = app.device(&key).cloned() else { return };
    if let Some(reason) = app.lighting_push_disable_reason(&key, &dev.spec, &crate::core::model::EffectSpec::preset(crate::core::model::EffectKind::Static), true) {
        app.viz_error = Some(format!("Visualizer cannot start: {reason}"));
        return;
    }
    if !crate::driver::k64_pid_supported_pub(dev.spec.pid) {
        app.viz_error = Some(format!("{} is not a Kraken V4 model; the visualizer streams only to the wired Kraken V4.", dev.spec.name));
        return;
    }
    if dev.spec.pid == 0x056C {
        app.viz_error = Some("The wireless dongle does not take live streamed frames. Connect the USB cable (wired 0x056B) to use the visualizer.".into());
        return;
    }
    let lb = match crate::loopback::Loopback::start_seconds(2) {
        Some(lb) => lb,
        None => {
            app.viz_error = Some("WASAPI loopback could not open the default Windows playback endpoint.".into());
            return;
        }
    };
    // Arm the held wired session and show frame #0 through the normal custom-frame push.
    let colors = vec![[10u8, 10, 10]; dev.spec.mesh_zones().clamp(1, 15)];
    if let Err(e) = app.push_colors_key_result(&key, &colors) {
        app.viz_error = Some(format!("Visualizer could not arm the headset: {e}"));
        return;
    }
    app.viz_loop = Some(lb);
    app.viz_on = true;
    app.viz_frames = 1;
    app.viz_error = None;
    app.viz_next = None;
    app.viz_started = Some(Instant::now());
    app.viz_peak = 0.0;
    app.viz_bands = [0.0; 9];
    app.engine.log(
        crate::driver::LogLevel::Info,
        format!("Chroma Visualizer started: streaming audio-reactive frames at {VIZ_FPS} fps to {} from the default Windows playback endpoint.", dev.spec.name),
    );
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let targets = app.lighting_devices();
    // Only the wired Kraken V4 (USB 0x056B) takes live streamed frames. Other devices and
    // the wireless dongle are not offered as targets and get no start control.
    let wired: Vec<crate::app::RuntimeDevice> = targets.iter().filter(|d| d.spec.pid == 0x056B).cloned().collect();
    if !app.viz_on && !wired.is_empty() && !wired.iter().any(|d| d.key == app.viz_target) {
        app.viz_target = wired[0].key.clone();
    }
    let selected = wired.iter().find(|d| d.key == app.viz_target).cloned();
    let viz_reason = if let Some(t) = &selected {
        app.lighting_push_disable_reason(&t.key, &t.spec, &crate::core::model::EffectSpec::preset(crate::core::model::EffectKind::Static), true)
    } else if targets.is_empty() {
        Some("No Razer lighting device is detected. Connect the wired Kraken V4 (USB 0x056B) to use the visualizer.".into())
    } else {
        Some("Only the wired Kraken V4 (USB 0x056B) takes live frames. The wireless dongle and other devices do not; connect the USB cable to use the visualizer.".into())
    };

    page_header(
        ui,
        "Chroma",
        "Visualizer",
        "Audio-reactive lighting: the LEDs follow the sound playing on the default Windows playback endpoint.",
        |_ui| {},
    );
    ui.add_space(8.0);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "CHROMA VISUALIZER", "WASAPI loopback audio is split into 9 bands and pushed as real LED frames to the wired Kraken V4.");
        ui.add_space(4.0);
        if let Some(t) = &selected {
            let mut on = app.viz_on;
            let can_toggle = viz_reason.is_none() || app.viz_on;
            let toggle = ui.add_enabled_ui(can_toggle, |ui| razer_toggle(ui, &mut on, "Chroma Visualizer on"));
            if toggle.inner {
                if on {
                    start_visualizer(app);
                } else {
                    app.stop_visualizer("switched off");
                }
            }
            if let Some(reason) = &viz_reason {
                if !can_toggle {
                    toggle.response.on_disabled_hover_text(reason);
                }
            }
            ui.add_space(2.0);
            ui.label(note(ui, &format!("The visualizer follows the default Windows playback endpoint (music, a video or a game). It streams at 25 fps to {} (wired Kraken V4, USB 0x056B).", t.spec.name)));
            ui.add_space(6.0);
            let names: Vec<(String, String)> = wired.iter().map(|d| (d.key.clone(), app.data.device_display_name(&d.key, &d.spec))).collect();
            ui.horizontal(|ui| {
                ui.label(label("TARGET DEVICE"));
                let sel_name = names.iter().find(|(k, _)| *k == app.viz_target).map(|(_, n)| n.clone()).unwrap_or_else(|| "No wired Kraken V4".into());
                let mut sel = app.viz_target.clone();
                egui::ComboBox::from_id_salt("viz_target").selected_text(RichText::new(sel_name).size(12.5).color(ink())).width(240.0).show_ui(ui, |ui| {
                    for (key, name) in &names {
                        ui.selectable_value(&mut sel, key.clone(), name);
                    }
                });
                if sel != app.viz_target {
                    if app.viz_on {
                        app.stop_visualizer("target device changed");
                    }
                    app.viz_target = sel;
                }
            });
        }
        if let Some(reason) = &viz_reason {
            ui.label(RichText::new(if selected.is_some() { format!("Visualizer is off: {reason}") } else { reason.clone() }).size(11.5).color(amber()));
        }
        if wired.is_empty() {
            ui.label(note(ui, "What still needs the headset: the Kraken V4 must be connected with its USB-C cable so Windows shows the wired USB device 0x056B. Only that wired link takes live streamed LED frames. The 0x056C wireless dongle carries audio and THX controls only, so this page draws no start control and no target list for it."));
        }
        if let Some(lb) = app.viz_loop.as_ref() {
            let info = lb.info();
            ui.label(note(ui, &format!("Audio source: {} ({} Hz, {} channels, 32-bit float loopback).", info.endpoint, info.rate, info.channels)));
        } else {
            ui.label(note(ui, "Audio source: default Windows playback endpoint (WASAPI loopback, opened when the visualizer starts)."));
        }
    });

    ui.add_space(10.0);
    ui.columns(2, |cols| {
        // -- Preview ------------------------------------------------------------
        card_frame().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "PREVIEW", "Nine LED rings show the live band values sent to the headset.");
            ui.add_space(6.0);
            let zones = 9usize;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 120.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            let cell_w = rect.width() / zones as f32;
            for z in 0..zones {
                let band = app.viz_bands[z];
                let v = (0.10 + band * 1.20).clamp(0.05, 1.0);
                let c = crate::core::lighting::hsv_to_rgb((z as f32 / zones as f32) * 0.82, 0.95, v);
                let cx = rect.left() + cell_w * (z as f32 + 0.5);
                let cy = rect.top() + 44.0;
                painter.circle_filled(egui::pos2(cx, cy), 16.0, Color32::from_rgb(c[0], c[1], c[2]));
                painter.circle_stroke(egui::pos2(cx, cy), 16.0, egui::Stroke::new(1.5_f32, border()));
                let bar_h = band * 40.0;
                painter.rect_filled(
                    egui::Rect::from_min_max(egui::pos2(cx - 6.0, rect.bottom() - 8.0 - bar_h), egui::pos2(cx + 6.0, rect.bottom() - 8.0)),
                    2.0,
                    Color32::from_rgb(c[0], c[1], c[2]),
                );
            }
            ui.label(note(ui, &format!("Overall level {:.0}% · {} frames pushed to the headset.", app.viz_peak * 100.0, app.viz_frames)));
        });
        // -- Status -------------------------------------------------------------
        card_frame().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "STATUS", "Real device writes only; failures stop the visualizer and show the reason.");
            ui.add_space(4.0);
            kv_row(ui, "State", if app.viz_on { "Running (streaming frames)" } else { "Off" });
            kv_row(ui, "Frames pushed", &format!("{}", app.viz_frames));
            kv_row(ui, "Rate", &format!("{VIZ_FPS} fps (40 ms per frame)"));
            kv_row(ui, "Audio", "WASAPI loopback, default playback endpoint");
            if let Some(err) = &app.viz_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(11.5).color(amber()));
            }
            ui.add_space(6.0);
            ui.label(note(ui, "\"Enable for selected apps\" is not shown: the visualizer follows the Windows default playback device while it is on."));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_pcm(hz: f32, amp: f32, frames: usize) -> Vec<u8> {
        let mut pcm = Vec::with_capacity(frames * 8);
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            let s = (std::f32::consts::TAU * hz * t).sin() * amp;
            pcm.extend_from_slice(&s.to_le_bytes());
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        pcm
    }

    #[test]
    fn analyze_pcm_reacts_only_to_real_signal() {
        let mut bands = [0f32; 9];
        let mut peak = 0f32;
        // No input data gives no reading and no invented bars.
        analyze_pcm(&[], &mut bands, &mut peak);
        assert_eq!(peak, 0.0);
        assert!(bands.iter().all(|v| *v == 0.0));
        // A real 1 kHz sine at -6 dBFS drives the peak and the 1 kHz band.
        let pcm = sine_pcm(1000.0, 0.5, 4096);
        for _ in 0..3 {
            analyze_pcm(&pcm, &mut bands, &mut peak);
        }
        assert!(peak > 0.3, "peak {peak}");
        let (top, _) = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();
        assert_eq!(BAND_HZ[top], 1000.0, "top band {} Hz, bands {bands:?}", BAND_HZ[top]);
        // A 4 kHz tone moves the peak band to 4 kHz.
        let pcm4 = sine_pcm(4000.0, 0.5, 4096);
        let mut b4 = [0f32; 9];
        let mut p4 = 0f32;
        for _ in 0..3 {
            analyze_pcm(&pcm4, &mut b4, &mut p4);
        }
        let (top4, _) = b4
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();
        assert_eq!(BAND_HZ[top4], 4000.0, "top band {} Hz, bands {b4:?}", BAND_HZ[top4]);
        // Silence decays to zero.
        let silent = vec![0u8; 4096 * 8];
        for _ in 0..40 {
            analyze_pcm(&silent, &mut bands, &mut peak);
        }
        assert!(peak < 0.01, "silent peak {peak}");
        assert!(bands.iter().all(|v| *v < 0.02), "silent bands {bands:?}");
    }
}
