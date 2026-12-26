//! Chroma Effects: gallery of quick effects with animated previews and per-device settings.

use eframe::egui::{self, Align, Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::core::lighting::{quick_frame, render_effect};
use crate::core::model::*;

/// Chroma page strip: DASHBOARD is a selected-pill label (not a button), the other names
/// are plain grey labels. Nothing here is clickable, so no dead button is shown.
fn chroma_strip(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
        Frame::new()
            .fill(accent())
            .corner_radius(14)
            .inner_margin(Margin::symmetric(18, 6))
            .show(ui, |ui| {
                ui.label(RichText::new("DASHBOARD").size(11.5).strong().color(on_accent()));
            });
        ui.label(RichText::new("DEVICES & MODULES").size(11.5).strong().color(text_dim()));
        ui.label(RichText::new("CHROMA APPS").size(11.5).strong().color(text_dim()));
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, border_soft());
    ui.add_space(8.0);
}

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
        chroma_strip(ui);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "Apply lighting effects", "Pick a quick effect, tune it and push it to a detected device.");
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
    chroma_strip(ui);
    ui.horizontal(|ui| {
        card_heading(ui, "Apply lighting effects");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
            ui.label(RichText::new("TARGET DEVICE").size(10.0).strong().color(muted_fg()));
        });
    });
    ui.add_space(8.0);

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
            card_frame().show(ui, |ui| {
                ui.set_width(left_w - 40.0);
                card_heading_row(ui, "Quick effects", "Pick an effect for the target device. Tune it in the panel on the right, then push it.");
                ui.add_space(8.0);
                let gap = 10.0;
                let per_row = 4usize;
                let card_w = ((left_w - 40.0 - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
                let kinds = crate::driver::lighting_effect_choices(&spec);
                for row in kinds.chunks(per_row) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                        for kind in row {
                            let selected = settings.lighting.effect.kind == *kind;
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, 104.0), Sense::click());
                            let painter = ui.painter();
                            let bg = if selected {
                                card_selected()
                            } else if resp.hovered() {
                                soft_fill()
                            } else {
                                input_bg()
                            };
                            painter.rect_filled(rect, CornerRadius::same(soft_radius()), bg);
                            painter.rect_stroke(
                                rect,
                                CornerRadius::same(soft_radius()),
                                Stroke::new(if selected { 1.4 } else { 1.0_f32 }, if selected { accent() } else if resp.hovered() { border() } else { border() }),
                                egui::StrokeKind::Inside,
                            );
                            let preview_fx = EffectSpec::preset(*kind);
                            let colors: Vec<Rgb> = (0..12).map(|z| render_effect(&preview_fx, z, 12, time)).collect();
                            // Round effect icon: dark disc with a ring of the effect colours.
                            let center = egui::pos2(rect.center().x, rect.top() + 32.0);
                            painter.circle_filled(center, 21.0, input_bg());
                            let ring = colors.iter().find(|c| c[0] + c[1] + c[2] > 30).copied().unwrap_or([68, 214, 44]);
                            painter.circle_stroke(center, 21.0, Stroke::new(2.0_f32, if selected { accent() } else { rgb_color(ring) }));
                            let inner = colors.get(4).copied().unwrap_or(ring);
                            painter.circle_filled(center, 9.0, Color32::from_rgba_unmultiplied(inner[0], inner[1], inner[2], 210));
                            // What makes the light on this target: Static is one direct frame; every
                            // animated effect, including Wave, is streamed by the app on the wired Kraken V4.
                            let k64_target = crate::driver::k64_pid_supported(spec.pid);
                            let brand_target = matches!(spec.brand, Brand::Logitech | Brand::RedDragon);
                            let (tag, tag_col) = if *kind == EffectKind::Off {
                                ("DEVICE", cyan())
                            } else if k64_target {
                                if *kind == EffectKind::Static { ("DEVICE", cyan()) } else { ("APP STREAM", amber()) }
                            } else if brand_target {
                                ("FIRMWARE", cyan())
                            } else if kind.is_software_rendered() {
                                ("APP", amber())
                            } else {
                                ("HARDWARE", cyan())
                            };
                            let label = kind.label().to_ascii_uppercase();
                            let label_chars = (((card_w - 10.0) / 6.2).floor() as usize).max(8);
                            painter.text(egui::pos2(rect.center().x, rect.top() + 66.0), Align2::CENTER_CENTER, truncate(&label, label_chars), FontId::proportional(10.0), if selected { ink() } else { ink() });
                            painter.text(egui::pos2(rect.center().x, rect.top() + 84.0), Align2::CENTER_CENTER, tag, FontId::monospace(8.0), tag_col);
                            // Long taglines end with an ellipsis at narrow widths; hover shows the full text.
                            if resp.on_hover_text(format!("{} · {}", kind.label(), kind.tagline())).clicked() && !selected {
                                pick_effect = Some(*kind);
                            }
                        }
                    });
                    ui.add_space(2.0);
                }
            });
            ui.add_space(8.0);
            if crate::driver::is_ornata_v3(&spec) {
                ui.label(note(ui, "Razer Ornata V3: Off, Static, Breathing, Spectrum and Wave run on the keyboard itself. Reactive, Starlight, Wheel and the app-rendered effects are not offered for this keyboard because its firmware has no command for them."));
            } else {
                ui.label(note(ui, "Off sends the lighting-off command. Static sends one frame. Every animated effect, including Wave, is rendered by the app and streamed at 25 fps on the held wired Kraken V4 session while this page stays open. Logitech and RedDragon lighting use firmware modes; a push states when an effect is sent as the nearest firmware mode (for example Static base colour) because the device has no mode for it."));
            }
            ui.add_space(4.0);
            if crate::driver::lighting_studio_entry_available(&spec) {
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Open Chroma Studio").clicked() {
                        open_studio = true;
                    }
                });
            }
        });

        ui.add_space(14.0);

        // --- Tuning panel ------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            card_frame()
                .show(ui, |ui| {
                    ui.set_width(right_w - 40.0);
                    card_heading(ui, settings.lighting.effect.kind.label());
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(body(settings.lighting.effect.kind.tagline())).wrap());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut enabled = settings.lighting.enabled;
                            let enabled_label = if enabled { "ON" } else { "OFF" };
                            if razer_toggle(ui, &mut enabled, enabled_label) {
                                settings.lighting.enabled = enabled;
                                changed = true;
                            }
                        });
                    });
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
                    let preview_leds = if crate::driver::is_ornata_v3(&spec) { spec.capabilities.zones.max(1) as usize } else { spec.mesh_zones() };
                    ui.label(note(ui, &format!("Preview on {} · {} LEDs · {} zones", target_display, preview_leds, spec.capabilities.zones)));
                    if let Some(status) = &stream_status {
                        ui.label(RichText::new(status.as_str()).size(11.5).strong().color(accent()));
                    }
                    ui.add_space(6.0);
                    divider(ui);

                    let kind = fx.kind;
                    let p = &mut settings.lighting.effect.params;
                    let mut local_changed = false;

                    // PRIMARY COLOUR is shown only for effects that read color1 without their
                    // own colour controls. Wave ignores colour, and Breathing and Starlight
                    // render their own colour pickers below, so a picker here would be dead or
                    // a duplicate.
                    if matches!(kind, EffectKind::Static | EffectKind::Reactive) {
                        ui.label(label("PRIMARY COLOUR"));
                        ui.horizontal(|ui| {
                            if ui.color_edit_button_srgb(&mut p.color1).changed() {
                                local_changed = true;
                            }
                            ui.label(RichText::new(format!("#{:02X}{:02X}{:02X}", p.color1[0], p.color1[1], p.color1[2])).size(11.5).color(muted_fg()).monospace());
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
                            // Renderer: two_colors = true fades from primary (color1) to the
                            // reactive colour (color2); false flashes the primary colour on a
                            // dark rest colour. The reactive colour picker is only live when
                            // the fade mode is on, so it is shown only then.
                            if ui.checkbox(&mut p.two_colors, "Fade from primary colour to a reactive colour").changed() {
                                local_changed = true;
                            }
                            if p.two_colors {
                                ui.label(label("REACTIVE COLOUR"));
                                ui.horizontal(|ui| {
                                    if ui.color_edit_button_srgb(&mut p.color2).changed() {
                                        local_changed = true;
                                    }
                                });
                            } else {
                                ui.label(note(ui, "Reactive flashes use the primary colour above."));
                            }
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

                    // Speed for effects that support it. The Ornata V3 firmware runs Breathing,
                    // Spectrum and Wave at a fixed speed, so no speed control is shown for it.
                    if crate::driver::is_ornata_v3(&spec) {
                        if !matches!(kind, EffectKind::Off | EffectKind::Static) {
                            ui.label(note(ui, "The Ornata V3 runs Breathing, Spectrum and Wave at the keyboard's fixed speed; no speed value is sent."));
                        }
                    } else if !matches!(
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
                    card_heading(ui, "Brightness");
                    let mut brightness = settings.lighting.brightness as i32;
                    if razer_slider_i32(ui, &mut brightness, 0, 100, ui.available_width().min(320.0), "0", "100") {
                        settings.lighting.brightness = brightness.clamp(0, 100) as u8;
                        local_changed = true;
                    }
                    if local_changed {
                        changed = true;
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if secondary_button(ui, "Chroma Sync: apply to all confirmed devices").on_hover_text("Apply this effect, its on/off state and brightness to every detected device that has a confirmed lighting command.").clicked() {
                            sync_clicked = true;
                        }
                    });
                    let _ = (push_clicked, push_reason);
                    ui.label(note(ui, "Effect and brightness changes apply to the selected device automatically as soon as you change them. Chroma Sync applies the selected effect, on/off state and brightness to every device with a confirmed lighting command."));
                    ui.add_space(4.0);
                    let k64 = crate::driver::k64_pid_supported(spec.pid);
                    let note_text = if crate::driver::is_ornata_v3(&spec) {
                        "Razer Ornata V3: the effect and brightness are sent to the keyboard and then read back. If the keyboard does not apply them, the push reports that instead of claiming success."
                    } else if k64 && matches!(kind, EffectKind::Static | EffectKind::Off) {
                        "Kraken V4: Push sends one direct 9-LED RGB frame (0x0F/0x03), then the static effect (0xC0, mode 0x01) and brightness (0xC1) on collection 0xFF14. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8). This effect does not move."
                    } else if k64 {
                        "Kraken V4: Push sends frame #0 as a direct 9-LED RGB frame (0x0F/0x03), then the static effect (0xC0, mode 0x01) and brightness (0xC1) on collection 0xFF14. The first push on a new session also sends connect (0x02) and Force Chroma (0xE8). The app then streams a fresh direct frame every 40 ms (25 fps) on the held session, each logged with its timestamp, until the effect or a setting changes, you leave the page, or the app closes."
                    } else if kind.is_software_rendered() {
                        "This effect is rendered in the app. On keyboards and mice, Push sends only the Static base colour; per-key software frames are not sent. Headsets and mousepads use their device frame path."
                    } else {
                        "Hardware-native effect. Per-key keyboards, headsets and mousepads receive extended-matrix effect commands; mice and other devices receive standard-matrix commands."
                    };
                    ui.label(note(ui, note_text));
                });
        });
    });

    // --- Razer Chroma devices card ----------------------------------------
    ui.add_space(14.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "Razer Chroma devices", "Detected Razer lighting devices with the active effect brightness and battery.");
        ui.add_space(6.0);
        for d in &targets {
            let d_name = app.data.device_display_name(&d.key, &d.spec);
            let d_set = app.data.settings_for_device_ref(&d.key, &d.spec).clone();
            let battery = app.device(&d.key).and_then(|r| r.battery);
            Frame::new()
                .fill(input_bg())
                .stroke(Stroke::new(1.0_f32, border()))
                .corner_radius(CornerRadius::same(soft_radius()))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, accent());
                        ui.vertical(|ui| {
                            ui.label(RichText::new(d_name.to_ascii_uppercase()).size(13.0).strong().color(ink()));
                            ui.label(RichText::new(format!("{} · {}% brightness", d_set.lighting.effect.kind.label(), d_set.lighting.brightness)).size(11.5).color(muted_fg()));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary_button(ui, "Open device").clicked() {
                                app.open_device(&d.key);
                            }
                            if let Some((pct, charging)) = battery {
                                ui.label(RichText::new(format!("{pct}%{}", if charging { " · charging" } else { "" })).size(12.0).strong().color(if pct < 20 { red() } else { accent() }));
                                let (prect, _) = ui.allocate_exact_size(egui::vec2(22.0, 12.0), Sense::hover());
                                ui.painter().rect_stroke(prect, CornerRadius::same(2), Stroke::new(1.0_f32, if pct < 20 { red() } else { accent() }), egui::StrokeKind::Inside);
                                ui.painter().rect_filled(egui::Rect::from_min_size(prect.min + egui::vec2(2.0, 2.0), egui::vec2((prect.width() - 4.0) * pct as f32 / 100.0, prect.height() - 4.0)), 1.0, if pct < 20 { red() } else { accent() });
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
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
        // Brand lighting (Logitech HID++ 0x8070 zones / RedDragon EVision header) is not part of
        // the Razer auto-apply path, so apply the chosen effect through the brand command now.
        if matches!(spec.brand, Brand::Logitech | Brand::RedDragon) {
            match app.push_lighting_key_result(&target_key) {
                Ok(msg) => {
                    app.engine.log(crate::driver::LogLevel::Info, format!("Chroma Effects: {msg}"));
                    app.ok(msg);
                }
                Err(err) => {
                    app.engine.log(crate::driver::LogLevel::Warn, format!("Chroma Effects failed for {}: {err}", spec.name));
                    app.err(err);
                }
            }
        }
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
            .fill(surface())
            .stroke(Stroke::new(1.0_f32, border()))
            .corner_radius(CornerRadius::same(card_radius()))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(h3("Last Chroma Sync"));
                ui.label(note(ui, "Each device with a confirmed lighting command is pushed separately. Devices without a confirmed command, or where the command failed, are listed with the reason."));
                ui.add_space(6.0);
                apply_report_lines(ui, &report);
            });
    }
}
