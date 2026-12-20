//! Chroma Effects: gallery of quick effects with animated previews and per-device settings.

use eframe::egui::{self, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Margin, Rect, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::core::lighting::{quick_frame, render_effect};
use crate::core::model::*;

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let targets = app.lighting_devices();
    if targets.is_empty() {
        page_header(ui, "Quick lighting", "Chroma Effects", "No Razer lighting device found.", |_ui| {});
        Frame::new().fill(SURFACE).stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(18)).show(ui, |ui| {
            empty_state(
                ui,
                "No Razer lighting device found",
                "Connect a Razer lighting device and press Rescan HID.",
            );
        });
        return;
    }
    if !targets.iter().any(|d| d.key == app.effects_target) {
        app.effects_target = targets[0].key.clone();
    }

    let target_names: Vec<(String, String)> = targets
        .iter()
        .map(|d| (d.key.clone(), app.data.device_display_name(&d.key, &d.spec)))
        .collect();
    page_header(
        ui,
        "Quick lighting",
        "Chroma Effects",
        "Pick an effect, tune it live in the preview, then push it to a device or the whole lighting fleet.",
        |ui| {
            ui.label(RichText::new("TARGET DEVICE").size(10.0).strong().color(MUTED));
            let names: Vec<(String, String)> = target_names.clone();
            let sel_name = names.iter().find(|(k, _)| *k == app.effects_target).map(|(_, n)| n.clone()).unwrap_or_default();
            let mut sel = app.effects_target.clone();
            ComboBox::from_id_salt("fx_target").selected_text(sel_name).width(220.0).show_ui(ui, |ui| {
                for (key, name) in &names {
                    ui.selectable_value(&mut sel, key.clone(), name);
                }
            });
            if sel != app.effects_target {
                let prev_pid = app.device(&app.effects_target).map(|d| d.spec.pid);
                let prev_path = app.interface_for(&app.effects_target).map(|i| i.device_path);
                app.effects_target = sel;
                if let Some(pid) = prev_pid {
                    app.engine.stop_kraken_stream_for(pid, prev_path.as_deref(), "target device changed");
                }
            }
        },
    );

    let target_key = app.effects_target.clone();
    let Some(dev) = app.device(&target_key).cloned() else { return };
    let spec = dev.spec.clone();
    let target_display = app.data.device_display_name(&target_key, &spec);
    let mut settings = app.data.settings_for_device(&target_key, &spec).clone();
    let push_reason = app.lighting_push_disable_reason(&target_key, &spec, &settings.lighting.effect, settings.lighting.enabled);
    let mut changed = false;
    let mut pick_effect: Option<EffectKind> = None;
    let mut push_clicked = false;
    let mut sync_clicked = false;
    let mut open_studio = false;
    let time = app.anim_time;
    let iface_path = app.interface_for(&target_key).map(|i| i.device_path);
    let stream_status = app.engine.kraken_stream_status_for(spec.pid, iface_path.as_deref());

    let total_w = ui.available_width();
    let left_w = (total_w * 0.58).max(440.0).min(total_w - 330.0);
    let right_w = (total_w - left_w - 14.0).max(310.0);

    ui.horizontal_top(|ui| {
        // --- Effect gallery ---------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let gap = 10.0;
            let card_w = ((left_w - gap * 2.0) / 3.0).floor();
            let kinds = EffectKind::all_quick();
            for row in kinds.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for kind in row {
                        let selected = settings.lighting.effect.kind == *kind;
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, 100.0), Sense::click());
                        let painter = ui.painter();
                        let bg = if selected {
                            Color32::from_rgb(16, 34, 34)
                        } else if resp.hovered() {
                            Color32::from_rgb(21, 32, 50)
                        } else {
                            SURFACE
                        };
                        painter.rect_filled(rect, CornerRadius::same(12), bg);
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(12),
                            Stroke::new(if selected { 1.5 } else { 1.0_f32 }, if selected { ACCENT } else if resp.hovered() { Color32::from_rgb(58, 84, 112) } else { BORDER }),
                            egui::StrokeKind::Inside,
                        );
                        let preview_fx = EffectSpec::preset(*kind);
                        let colors: Vec<Rgb> = (0..12).map(|z| render_effect(&preview_fx, z, 12, time)).collect();
                        let strip = Rect::from_min_size(rect.min + egui::vec2(12.0, 12.0), egui::vec2(rect.width() - 24.0, 34.0));
                        draw_strip(painter, strip, &colors, 7);
                        // What makes the light on this target: Static is one direct frame; every
                        // animated effect, including Wave, is streamed by the app on the wired Kraken V4.
                        let k64_target = crate::driver::k64_pid_supported(spec.pid);
                        let (tag, tag_col) = if k64_target {
                            if *kind == EffectKind::Static { ("DEVICE", CYAN) } else { ("APP STREAM", AMBER) }
                        } else if kind.is_software_rendered() {
                            ("APP", AMBER)
                        } else {
                            ("HARDWARE", CYAN)
                        };
                        let tag_w = if tag.len() > 4 { 78.0 } else { 40.0 };
                        let tag_rect = Rect::from_min_size(rect.min + egui::vec2(12.0, 50.0), egui::vec2(tag_w, 14.0));
                        painter.text(tag_rect.left_center(), Align2::LEFT_CENTER, tag, FontId::monospace(9.0), tag_col);
                        painter.text(rect.min + egui::vec2(12.0, 67.0), Align2::LEFT_CENTER, kind.label(), FontId::proportional(14.0), TEXT);
                        let tagline_chars = (((card_w - 24.0) / 4.7).floor() as usize).max(12);
                        painter.text(rect.min + egui::vec2(12.0, 85.0), Align2::LEFT_CENTER, truncate(kind.tagline(), tagline_chars), FontId::proportional(10.5), MUTED);
                        // Long taglines end with an ellipsis at narrow widths; hover shows the full text.
                        if resp.on_hover_text(kind.tagline()).clicked() && !selected {
                            pick_effect = Some(*kind);
                        }
                    }
                });
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
            ui.label(note(ui, "Static sends one frame. Every animated effect, including Wave, is rendered by the app and streamed at 25 fps on the held wired Kraken V4 session while this page stays open."));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if secondary_button(ui, "Open Chroma Studio").clicked() {
                    open_studio = true;
                }
            });
        });

        ui.add_space(14.0);

        // --- Tuning panel ------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    ui.horizontal(|ui| {
                        ui.label(h2(settings.lighting.effect.kind.label()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut enabled = settings.lighting.enabled;
                            if toggle_chip(ui, &mut enabled, "LIGHTING ON", "OFF") {
                                settings.lighting.enabled = enabled;
                                changed = true;
                            }
                        });
                    });
                    ui.label(body(settings.lighting.effect.kind.tagline()));
                    ui.add_space(4.0);

                    // Live preview strip on the target device
                    let fx = &settings.lighting.effect;
                    let colors: Vec<Rgb> = (0..18).map(|z| render_effect(fx, z, 18, time)).collect();
                    let (preview_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::hover());
                    draw_strip(ui.painter(), preview_rect, &colors, 7);
                    ui.add_space(6.0);

                    let device_frame = quick_frame(&spec, fx, settings.lighting.brightness, time);
                    let canvas_h = match spec.layout {
                        LayoutKind::Keyboard => 150.0,
                        _ => 120.0,
                    };
                    mesh_preview(ui, spec.layout, &device_frame, egui::vec2(ui.available_width(), canvas_h));
                    ui.label(note(ui, &format!("Preview on {} · {} LEDs · {} zones", target_display, spec.mesh_zones(), spec.capabilities.zones)));
                    if let Some(status) = &stream_status {
                        ui.label(RichText::new(status.as_str()).size(11.5).strong().color(ACCENT));
                    }
                    ui.add_space(6.0);
                    divider(ui);

                    let kind = fx.kind;
                    let p = &mut settings.lighting.effect.params;
                    let mut local_changed = false;

                    if !matches!(kind, EffectKind::Off | EffectKind::Spectrum | EffectKind::Ripple | EffectKind::Fire | EffectKind::Wheel | EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph) {
                        ui.label(label("PRIMARY COLOUR"));
                        ui.horizontal(|ui| {
                            if ui.color_edit_button_srgb(&mut p.color1).changed() {
                                local_changed = true;
                            }
                            ui.label(RichText::new(format!("#{:02X}{:02X}{:02X}", p.color1[0], p.color1[1], p.color1[2])).size(11.5).color(MUTED).monospace());
                        });
                    }
                    match kind {
                        EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph | EffectKind::Ripple | EffectKind::Fire | EffectKind::Starlight => {
                            ui.label(label(if matches!(kind, EffectKind::Starlight) { "STAR COLOURS" } else { "COLOURS" }));
                            ui.horizontal(|ui| {
                                if ui.color_edit_button_srgb(&mut p.color1).changed() {
                                    local_changed = true;
                                }
                                if matches!(kind, EffectKind::Starlight) {
                                    if ui.checkbox(&mut p.two_colors, "Two colours").changed() {
                                        local_changed = true;
                                    }
                                    if p.two_colors && ui.checkbox(&mut p.random_color, "Random colours").changed() {
                                        local_changed = true;
                                    }
                                    if p.two_colors && !p.random_color && ui.color_edit_button_srgb(&mut p.color2).changed() {
                                        local_changed = true;
                                    }
                                } else {
                                    if ui.color_edit_button_srgb(&mut p.color2).changed() {
                                        local_changed = true;
                                    }
                                    if matches!(kind, EffectKind::Gradient | EffectKind::Sweep | EffectKind::Morph) {
                                        if ui.checkbox(&mut p.two_colors, "Reverse / dual tone").changed() {
                                            local_changed = true;
                                        }
                                    }
                                }
                            });
                        }
                        EffectKind::Breathing => {
                            if ui.checkbox(&mut p.random_color, "Random colour each breath").changed() {
                                local_changed = true;
                            }
                            if !p.random_color {
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut p.two_colors, "Two colours").changed() {
                                        local_changed = true;
                                    }
                                    if ui.color_edit_button_srgb(&mut p.color1).changed() {
                                        local_changed = true;
                                    }
                                    if p.two_colors && ui.color_edit_button_srgb(&mut p.color2).changed() {
                                        local_changed = true;
                                    }
                                });
                            }
                        }
                        EffectKind::Reactive => {
                            ui.label(label("REACTIVE COLOUR"));
                            ui.horizontal(|ui| {
                                if ui.color_edit_button_srgb(&mut p.color2).changed() {
                                    local_changed = true;
                                }
                                if ui.checkbox(&mut p.two_colors, "Use primary colour").changed() {
                                    local_changed = true;
                                }
                            });
                            ui.label(label("FADE LENGTH"));
                            let mut mode = p.reactive_mode;
                            if choice_chips(ui, &mut mode, &[
                                (ReactiveMode::Short, "Short"),
                                (ReactiveMode::Medium, "Medium"),
                                (ReactiveMode::Long, "Long"),
                            ]) {
                                p.reactive_mode = mode;
                                local_changed = true;
                            }
                        }
                        EffectKind::Wave | EffectKind::Wheel => {
                            ui.label(label("DIRECTION"));
                            let mut dir = p.direction;
                            if choice_chips(ui, &mut dir, &[
                                (WaveDirection::LeftToRight, if kind == EffectKind::Wheel { "Clockwise" } else { "Left -> right" }),
                                (WaveDirection::RightToLeft, if kind == EffectKind::Wheel { "Counter-clockwise" } else { "Right -> left" }),
                            ]) {
                                p.direction = dir;
                                local_changed = true;
                            }
                        }
                        _ => {}
                    }

                    // Speed for effects that support it.
                    if !matches!(
                        kind,
                        EffectKind::Off | EffectKind::Static | EffectKind::Spectrum | EffectKind::Wheel | EffectKind::Reactive
                    ) {
                        ui.label(label("SPEED"));
                        ui.horizontal(|ui| {
                            let mut speed = p.speed as f64;
                            if ui.add(egui::Slider::new(&mut speed, 0.2..=3.0).show_value(true)).changed() {
                                p.speed = speed as f32;
                                local_changed = true;
                            }
                        });
                    }
                    ui.add_space(6.0);
                    ui.label(label("BRIGHTNESS"));
                    let mut brightness = settings.lighting.brightness as u32;
                    if ui.add(egui::Slider::new(&mut brightness, 0..=100).suffix("%")).changed() {
                        settings.lighting.brightness = brightness as u8;
                        local_changed = true;
                    }
                    if local_changed {
                        changed = true;
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_button_with(ui, "Push to device", push_reason.is_none(), push_reason.as_deref().unwrap_or("")).clicked() {
                            push_clicked = true;
                        }
                        if secondary_button(ui, "Chroma Sync: apply to all confirmed devices").clicked() {
                            sync_clicked = true;
                        }
                    });
                    if let Some(reason) = &push_reason {
                        ui.label(RichText::new(format!("Push to device is off: {reason}")).size(11.5).color(AMBER));
                    }
                    ui.label(note(ui, "Chroma Sync applies the selected effect, on/off state and brightness to every device with a confirmed lighting command. Each device is pushed separately with its own result line; a failure does not stop the others."));
                    ui.add_space(4.0);
                    let k64 = crate::driver::k64_pid_supported(spec.pid);
                    let note_text = if k64 && matches!(kind, EffectKind::Static | EffectKind::Off) {
                        "Kraken V4: Push sends one direct 9-LED RGB frame (0x0F/0x03), then the static effect (0xC0, mode 0x01) and brightness (0xC1) on collection 0xFF14. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8). This effect does not move."
                    } else if k64 {
                        "Kraken V4: Push sends frame #0 as a direct 9-LED RGB frame (0x0F/0x03), then the static effect (0xC0, mode 0x01) and brightness (0xC1) on collection 0xFF14. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8). The app then streams a fresh direct frame every 40 ms (25 fps) on the held session, each logged with its timestamp, until the effect or a setting changes, you leave the page, or the app closes."
                    } else if kind.is_software_rendered() {
                        "This effect is rendered in the app. Push sends custom-frame reports (75 LEDs on per-key keyboards, single-row frames on other layouts). Software effects default to full 100% brightness in the frame path."
                    } else {
                        "Hardware-native effect. Per-key keyboards, headsets and mousepads receive extended-matrix effect commands; mice and other devices receive standard-matrix commands."
                    };
                    ui.label(note(ui, note_text));
                });
        });
    });

    let picked_card = pick_effect.is_some();
    if let Some(kind) = pick_effect {
        settings.lighting.enabled = true;
        settings.lighting.effect = EffectSpec::preset(kind);
        changed = true;
    }
    if changed {
        let s = app.data.settings_for_device(&target_key, &spec);
        *s = settings;
        app.dirty();
        // A new card or a tuning edit stops this device's running stream until the next push.
        app.engine.stop_kraken_stream_for(
            spec.pid,
            iface_path.as_deref(),
            if picked_card { "effect changed" } else { "effect settings changed" },
        );
    }
    if push_clicked {
        app.push_lighting_key(&target_key);
    }
    if sync_clicked {
        let sync = app.data.settings_for_device(&target_key, &spec).clone().lighting;
        let report = app.chroma_sync_apply(&sync.effect, sync.enabled, sync.brightness);
        let (sent, skipped, failed) = report.counts();
        let msg = format!(
            "Chroma Sync '{}': {sent} sent, {skipped} skipped, {failed} failed. Per-device results are below.",
            sync.effect.kind.label()
        );
        if failed > 0 {
            app.err(msg);
        } else {
            app.ok(msg);
        }
    }
    if open_studio {
        app.navigate(Page::Studio);
    }

    if let Some(report) = app.chroma_sync_report.clone() {
        ui.add_space(12.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(h3("Last Chroma Sync"));
                ui.label(note(ui, "Each device with a confirmed lighting command is pushed separately. Devices without a confirmed command, or where the command failed, are listed with the reason."));
                ui.add_space(6.0);
                apply_report_lines(ui, &report);
            });
    }
}
