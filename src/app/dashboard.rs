//! Dashboard: active profile, safety guard, fleet summary, quick actions.

use eframe::egui::{self, Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::core::lighting::render_effect;
use crate::core::model::*;
use crate::driver;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut action: Option<Page> = None;
    let mut rescan = false;
    let mut open_key: Option<String> = None;

    page_header(
        ui,
        "Overview",
        "Control deck",
        "One workspace for Razer lighting, remapping, audio profiles and automation.",
        |ui| {
            if secondary_button(ui, "Rescan HID").clicked() {
                rescan = true;
            }
        },
    );

    // --- Detected-now status line (real HID scan state only) ----------------
    let detected_pids: Vec<u16> = app
        .devices
        .iter()
        .filter(|d| d.origin == DeviceOrigin::Detected)
        .map(|d| d.spec.pid)
        .collect();
    let any_connected = !detected_pids.is_empty();
    let status_line = super::machine_status_line(&detected_pids, &app.dongle_link);
    let strip_w = ui.available_width();
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, if any_connected { BORDER } else { AMBER }))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 9))
        .show(ui, |ui| {
            ui.set_width(strip_w - 28.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                ui.label(RichText::new("DETECTED NOW").size(10.0).strong().color(ACCENT).monospace());
                ui.label(RichText::new(status_line.as_str()).size(12.5).strong().color(if any_connected { TEXT } else { AMBER }));
            });
        });
    ui.add_space(10.0);

    if app.devices.is_empty() {
        banner(
            ui,
            AMBER,
            "No Razer device found.",
            "Connect a Razer device with a USB data cable and press Rescan HID. You can still edit profiles, macros and linked games, or browse the Device Catalog on the Devices page.",
        );
        ui.add_space(10.0);
    }

    // --- Hero row: active profile + safety guard ---------------------------
    let profile = app.data.active_profile().clone();
    let devices = app.devices.clone();
    let lighting_count = devices.iter().filter(|d| d.spec.capabilities.lighting).count();
    let total_zones: usize = devices.iter().map(|d| d.spec.mesh_zones()).sum();
    let detected = devices.len();
    let guard_rows = driver::safety_summary(&app.engine, &app.data);
    let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;

    let total_w = ui.available_width();
    let gap = 14.0;
    let hero_w = (((total_w - gap) * 0.58).max(400.0)).min((total_w - gap - 300.0).max(400.0));
    let guard_w = (total_w - gap - hero_w).max(280.0);

    ui.horizontal_top(|ui| {
        // Hero card (vertical layout wrapper so Frame content stacks top-down)
        ui.vertical(|ui| {
            ui.set_width(hero_w);
            let hero = Frame::new()
                .fill(Color32::from_rgb(13, 20, 31))
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    ui.set_width(hero_w - 40.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width((hero_w - 180.0).max(180.0));
                            ui.label(RichText::new("ACTIVE PROFILE").size(10.5).strong().color(ACCENT).monospace());
                            ui.add_space(2.0);
                            ui.label(RichText::new(&profile.name).size(30.0).strong().color(TEXT));
                            let desc = if profile.description.is_empty() {
                                "No description yet. Edit profiles to link games and tune per-device settings."
                            } else {
                                profile.description.as_str()
                            };
                            ui.label(RichText::new(desc).size(13.0).color(TEXT_DIM));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), Sense::hover());
                            let c = rect.center();
                            let pc = rgb_color(profile.color);
                            ui.painter().circle_filled(c, 24.0, alpha(pc, 36));
                            ui.painter().circle_stroke(c, 24.0, Stroke::new(2.0_f32, pc));
                            ui.painter().circle_filled(c, 13.0, pc);
                            ui.painter().circle_filled(c + egui::vec2(20.0, -18.0), 4.0, CYAN);
                        });
                    });
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(7.0, 7.0);
                        badge(ui, &format!("{} MACRO(S)", app.data.macros.len()), CYAN);
                        badge(ui, &format!("{} LINKED GAME(S)", app.data.linked_games.len()), MAGENTA);
                        badge(ui, &format!("{} STUDIO LAYER(S)", app.data.studio.layers.len()), AMBER);
                        badge(ui, &format!("{} DEVICE PROFILE(S)", profile.device_settings.len()), ACCENT);
                    });
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                        if primary_button(ui, "Open Chroma Effects").clicked() {
                            action = Some(Page::Effects);
                        }
                        if secondary_button(ui, "Chroma Studio").clicked() {
                            action = Some(Page::Studio);
                        }
                        if ghost_button(ui, "Manage profiles ->").clicked() {
                            action = Some(Page::Profiles);
                        }
                    });
                });
            let r = hero.response.rect;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min + egui::vec2(0.0, 16.0), egui::vec2(3.0, r.height() - 32.0)),
                CornerRadius::same(2),
                rgb_color(profile.color),
            );
        });

        ui.add_space(gap);

        // Status card
        ui.vertical(|ui| {
            ui.set_width(guard_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(guard_w - 36.0);
                    ui.horizontal(|ui| {
                        ui.label(h3("Connection"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(ui, if live { "LIVE" } else { "OFFLINE" }, if live { ACCENT } else { AMBER });
                        });
                    });
                    ui.label(note(ui, "Writes go to detected Razer hardware. Optional pause-in-games and audio HID blocks live in Settings."));
                    ui.add_space(6.0);
                    for (label, ok, text) in guard_rows.iter().take(6) {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, if *ok { ACCENT } else { AMBER });
                            ui.label(RichText::new(label).size(12.0).strong().color(TEXT_DIM));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(text.as_str()).size(11.5).color(if *ok { MUTED } else { AMBER })).truncate());
                            });
                        });
                    }
                    ui.add_space(4.0);
                    if ghost_button(ui, "Open Driver Lab ->").clicked() {
                        action = Some(Page::DriverLab);
                    }
                });
        });
    });

    ui.add_space(12.0);

    // --- Stat tiles --------------------------------------------------------
    // Four equal columns stay on one row at every window size (no 3+1 wrap).
    let tiles: [(&str, String, String, Color32); 4] = [
        ("MY DEVICES", app.devices.len().to_string(), format!("{detected} detected by HID scan"), ACCENT),
        ("LIGHTING ZONES", total_zones.to_string(), format!("{lighting_count} lighting device(s)"), CYAN),
        ("STUDIO STACK", app.data.studio.layers.len().to_string(), "layers · top layer wins".to_string(), MAGENTA),
        ("MACROS", app.data.macros.len().to_string(), format!("{} linked game(s)", app.data.linked_games.len()), AMBER),
    ];
    ui.columns(4, |cols| {
        for (i, (label, value, sub, accent)) in tiles.iter().enumerate() {
            let w = cols[i].available_width();
            stat_tile(&mut cols[i], w, label, value, sub, *accent);
        }
    });

    ui.add_space(14.0);

    // --- Devices + activity ------------------------------------------------
    let left_w = (ui.available_width() * 0.60).max(420.0);
    let right_w = (ui.available_width() - left_w - 14.0).max(300.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(left_w - 32.0);
                    card_title(ui, "My Devices", |ui| {
                        if ghost_button(ui, "View all ->").clicked() {
                            action = Some(Page::Devices);
                        }
                    });
                    ui.label(note(ui, "Detected hardware comes from a read-only SetupAPI scan."));
                    ui.add_space(6.0);
                    if devices.is_empty() {
                        empty_state(ui, "No Razer device found", "Connect Razer hardware and press Rescan HID.");
                    }
                    let max_rows = 5;
                    for dev in devices.iter().take(max_rows) {
                        let spec = &dev.spec;
                        let display_name = app.data.device_display_name(&dev.key, spec);
                        let settings = app.data.settings_for_device_ref(&dev.key, spec);
                        let fx = &settings.lighting.effect;
                        let time = app.anim_time;
                        let colors: Vec<Rgb> = (0..9).map(|z| render_effect(fx, z, 9, time)).collect();
                        let (resp, _) = selectable_card(ui, app.selected_device.as_deref() == Some(dev.key.as_str()), ("dash-dev", &dev.key), |ui| {
                            ui.horizontal(|ui| {
                                // Mini strip preview
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(74.0, 30.0), Sense::hover());
                                draw_strip(ui.painter(), rect.shrink2(egui::vec2(2.0, 5.0)), &colors, 5);
                                ui.add_space(2.0);
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(RichText::new(&display_name).size(13.5).strong().color(TEXT)).truncate());
                                    ui.horizontal(|ui| {
                                        tiny_tag(ui, spec.pid_label().as_str(), MUTED);
                                        ui.label(RichText::new(format!("· {} · {}", spec.category.label(), fx.kind.label())).size(11.0).color(MUTED));
                                    });
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (txt, col) = origin_style(dev.origin);
                                    badge(ui, txt, col);
                                    badge(ui, spec.category.tag(), CYAN);
                                });
                            });
                        });
                        if resp.clicked() {
                            open_key = Some(dev.key.clone());
                        }
                        ui.add_space(2.0);
                    }
                    if devices.len() > max_rows {
                        ui.label(note(ui, &format!("+ {} more device(s) in Devices.", devices.len() - max_rows)));
                    }
                });

            ui.add_space(12.0);
            // Ecosystem strip
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(left_w - 32.0);
                    ui.label(h3("Workspace"));
                    ui.add_space(4.0);
                    ui.columns(4, |cols| {
                        let items = [
                            ("Effects", format!("{} quick presets", EffectKind::all_quick().len()), CYAN, Page::Effects),
                            ("Studio", format!("{} layer(s)", app.data.studio.layers.len()), MAGENTA, Page::Studio),
                            ("Profiles", format!("{} profile(s)", app.data.profiles.len()), AMBER, Page::Profiles),
                            ("Linked games", format!("{} game(s)", app.data.linked_games.len()), ACCENT, Page::Linked),
                        ];
                        for (i, (title, sub, col, page)) in items.into_iter().enumerate() {
                            cols[i].vertical(|ui| {
                                ui.label(RichText::new(title).size(12.0).strong().color(TEXT));
                                ui.label(RichText::new(sub).size(11.0).color(MUTED));
                                if ghost_button(ui, "Open ->").clicked() {
                                    action = Some(page);
                                }
                                let _ = col;
                            });
                        }
                    });
                });
        });

        ui.add_space(14.0);

        ui.vertical(|ui| {
            ui.set_width(right_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    ui.label(h3("Quick actions"));
                    ui.add_space(4.0);
                    for (label, page) in [
                        ("Browse Chroma effects", Page::Effects),
                        ("Open layered Chroma Studio", Page::Studio),
                        ("Build or record a macro", Page::Macros),
                        ("Link a game to a profile", Page::Linked),
                        ("Inspect protocol frames", Page::DriverLab),
                    ] {
                        if ui.add_sized([ui.available_width(), 32.0], Button::new(RichText::new(format!("->  {label}")).size(12.5).color(TEXT_DIM)).fill(SURFACE_2).stroke(Stroke::new(1.0_f32, BORDER_SOFT)).corner_radius(7)).clicked() {
                            action = Some(page);
                        }
                    }
                });

            ui.add_space(12.0);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    ui.label(h3("Recent activity"));
                    ui.add_space(4.0);
                    let logs: Vec<_> = app.engine.logs.iter().rev().take(5).cloned().collect();
                    if logs.is_empty() {
                        empty_state(ui, "No activity yet", "Commands and guard changes appear here.");
                    }
                    for log in logs {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&log.elapsed).size(10.5).color(MUTED).monospace());
                            ui.label(RichText::new(log.level.tag()).size(10.0).strong().color(rgb_color(log.level.color())).monospace());
                            ui.add(egui::Label::new(RichText::new(log.text).size(11.5).color(TEXT_DIM)).truncate());
                        });
                    }
                    ui.add_space(4.0);
                    if ghost_button(ui, "Open Driver Lab log ->").clicked() {
                        action = Some(Page::DriverLab);
                    }
                });
        });
    });

    if rescan {
        app.rescan();
    }
    if let Some(key) = open_key {
        app.open_device(&key);
    }
    if let Some(page) = action {
        app.navigate(page);
    }
}

fn origin_style(origin: DeviceOrigin) -> (&'static str, Color32) {
    match origin {
        DeviceOrigin::Detected => ("DETECTED", ACCENT),
    }
}

// Keep imports used even if sections change.
#[allow(dead_code)]
fn _unused(_: &ScrollArea) {}
