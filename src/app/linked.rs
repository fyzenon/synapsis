//! Linked Games: per-game profile switching and live-write pausing.

use eframe::egui::{self, Color32, ComboBox, Frame, CornerRadius, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::{linked_game_templates, normalize_exe};
use crate::driver::LogLevel;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    page_header(
        ui,
        "Automation",
        "Linked Games",
        "Switch profiles when a game starts. Each profile can also list programs that switch to it; add them on the Profiles page. Pause writes in games is optional and off by default.",
        |_ui| {},
    );

    if let Some(game) = app.engine.game_running().map(|s| s.to_string()) {
        banner(
            ui,
            AMBER,
            &format!("Game or fullscreen app detected: {game}."),
            if app.data.settings.block_during_games { "Pause writes in games is ON, so live HID writes and macro output pause while this process runs. Windows audio endpoints stay closed in either case." } else { "Pause writes in games is OFF, so live HID writes keep working. Windows audio endpoints stay closed while this process runs." },
        );
    } else {
        banner(
            ui,
            ACCENT,
            "No linked game, known Call of Duty process, or fullscreen foreground app is running.",
            "Synapsis checks process names and the foreground fullscreen window every two seconds. It never attaches to a game.",
        );
    }
    ui.add_space(10.0);

    // Global switches
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let mut a = app.data.settings.auto_switch_games;
                if toggle_chip(ui, &mut a, "AUTO-SWITCH ON", "AUTO-SWITCH OFF") {
                    app.data.settings.auto_switch_games = a;
                    app.dirty();
                    app.info(if a { "Auto-switch enabled." } else { "Auto-switch disabled." });
                }
                let mut b = app.data.settings.block_during_games;
                if toggle_chip(ui, &mut b, "PAUSE LIVE WRITES IN GAMES", "LIVE WRITES ALLOWED IN GAMES") {
                    app.data.settings.block_during_games = b;
                    app.dirty();
                    app.info(if b { "Live writes will pause during games." } else { "Live writes will run during games." });
                }
                ui.label(note(ui, "Linked games and Call of Duty names pause live writes when pause-in-games is ON. Any fullscreen foreground app also pauses them and keeps Windows audio endpoints closed."));
            });
        });

    ui.add_space(12.0);

    let total = ui.available_width();
    let left_w = (total * 0.40).clamp(330.0, 460.0);
    let right_w = (total - left_w - 14.0).max(360.0);

    ui.horizontal_top(|ui| {
        // --- Add game form --------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(left_w - 32.0);
                    ui.label(h3("Link a game"));
                    ui.label(note(ui, "One executable per entry. If the executable is already linked, this updates its name and profile."));
                    ui.add_space(8.0);
                    ui.label(label("GAME NAME"));
                    ui.add(egui::TextEdit::singleline(&mut app.linked_name).hint_text("Call of Duty").desired_width(f32::INFINITY));
                    ui.add_space(4.0);
                    ui.label(label("EXECUTABLE"));
                    ui.add(egui::TextEdit::singleline(&mut app.linked_exe).hint_text("cod.exe").desired_width(f32::INFINITY));
                    ui.add_space(4.0);
                    ui.label(label("PROFILE"));
                    let old_profile = app.linked_profile.clone();
                    let mut sel = old_profile.clone();
                    let profile_names: Vec<(String, String)> = app.data.profiles.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
                    let selected_name = profile_names.iter().find(|(id, _)| *id == sel).map(|(_, n)| n.clone()).unwrap_or_else(|| "Select profile".into());
                    ComboBox::from_id_salt("linked_profile_combo")
                        .selected_text(selected_name)
                        .width(left_w - 40.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in &profile_names {
                                ui.selectable_value(&mut sel, id.clone(), name);
                            }
                        });
                    if sel != old_profile && profile_names.iter().any(|(id, _)| *id == sel) {
                        app.linked_profile = sel;
                    }
                    ui.add_space(8.0);
                    ui.label(label("ONE-CLICK TEMPLATES"));
                    let templates = linked_game_templates();
                    ui.horizontal_wrapped(|ui| {
                        for (name, exe, short) in templates {
                            if secondary_button(ui, short).on_hover_text(format!("{name} · {exe}")).clicked() {
                                app.linked_name = name.to_string();
                                app.linked_exe = exe.to_string();
                            }
                        }
                    });
                    ui.add_space(8.0);
                    let can_link = !app.linked_name.trim().is_empty()
                        && !app.linked_exe.trim().is_empty()
                        && profile_names.iter().any(|(id, _)| *id == app.linked_profile);
                    let link_reason = "Enter a game name and an executable, and choose an existing profile.";
                    if primary_button_with(ui, "Link game", can_link, link_reason).clicked() {
                        let profile_id = app.linked_profile.clone();
                        match app.data.add_linked_game(&app.linked_name, &app.linked_exe, &profile_id) {
                            Some(_) => {
                                app.dirty();
                                app.engine.log(LogLevel::Info, format!("Linked game '{}' -> {} (profile-only, read-only watcher).", app.linked_name.trim(), normalize_exe(&app.linked_exe)));
                                app.linked_name.clear();
                                app.linked_exe.clear();
                                app.ok("Game linked. The process watcher will use it on the next scan.");
                            }
                            None => app.err("Enter a game name, an executable name, and pick an existing profile."),
                        }
                    }
                    if !can_link {
                        ui.label(RichText::new(link_reason).size(11.0).color(AMBER));
                    }
                    ui.add_space(6.0);
                    note(ui, "Synapsis stores only the executable name. Full paths are reduced to their file name.");
                });
        });

        ui.add_space(14.0);

        // --- Linked list ------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            let mut remove: Option<String> = None;
            let games = app.data.linked_games.clone();
            if games.is_empty() {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(right_w - 32.0);
                        empty_state(ui, "No linked games yet", "Use a template on the left to add Call of Duty, Apex Legends, Fortnite or another title.");
                    });
            }
            for (idx, game) in games.iter().enumerate() {
                let profile_name = app
                    .data
                    .profiles
                    .iter()
                    .find(|p| p.id == game.profile_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Missing profile".into());
                let running = game.is_running(&app.engine.processes);
                let restore_on = app.data.profiles.iter().find(|p| p.id == game.profile_id).map(|p| p.restore_on_exit);
                let mut enabled = game.enabled;
                let mut profile_sel = game.profile_id.clone();
                let mut profile_changed = false;
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, if running { Color32::from_rgb(110, 90, 42) } else { BORDER }))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(right_w - 32.0);
                        ui.horizontal(|ui| {
                            // Initials avatar
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                            let initials: String = game.name.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_ascii_uppercase();
                            ui.painter().rect_filled(rect, CornerRadius::same(9), Color32::from_rgb(24, 36, 54));
                            ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Inside);
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, if initials.is_empty() { "GM".to_string() } else { initials }, egui::FontId::proportional(14.0), CYAN);

                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&game.name).size(14.5).strong().color(TEXT));
                                    if running {
                                        badge(ui, "RUNNING", AMBER);
                                    }
                                    if !game.enabled {
                                        neutral_badge(ui, "DISABLED");
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&game.exe).size(12.0).color(CYAN).monospace());
                                    ui.label(RichText::new(format!("-> profile '{}'", profile_name)).size(12.0).color(MUTED));
                                });
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ghost_button(ui, "Remove").clicked() {
                                    remove = Some(game.id.clone());
                                }
                                if toggle_chip(ui, &mut enabled, "ON", "OFF") {
                                    if let Some(g) = app.data.linked_games.get_mut(idx) {
                                        g.enabled = enabled;
                                    }
                                    app.dirty();
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Profile").size(12.0).color(MUTED));
                            ComboBox::from_id_salt(("linked_row_profile", &game.id))
                                .selected_text(profile_name)
                                .width(190.0)
                                .show_ui(ui, |ui| {
                                    for p in &app.data.profiles {
                                        ui.selectable_value(&mut profile_sel, p.id.clone(), &p.name);
                                    }
                                });
                            if profile_sel != game.profile_id {
                                profile_changed = true;
                            }
                            ui.label(note(ui, "Matching is case-insensitive on the executable file name."));
                        });
                        ui.label(note(ui, match restore_on {
                            Some(true) => "The profile's Restore previous profile on exit is ON: the profile that was active before returns when this executable exits.",
                            Some(false) => "The profile's Restore previous profile on exit is OFF: the profile stays active after this executable exits.",
                            None => "This linked game points to a missing profile. Pick an existing profile above.",
                        }));
                    });
                if profile_changed {
                    if let Some(g) = app.data.linked_games.get_mut(idx) {
                        g.profile_id = profile_sel;
                    }
                    app.dirty();
                }
                ui.add_space(8.0);
            }
            if let Some(id) = remove {
                app.data.linked_games.retain(|g| g.id != id);
                app.dirty();
                app.info("Linked game removed.");
            }

            // Active process snapshot
            ui.add_space(6.0);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    ui.label(h3("Guard watch list"));
                    ui.label(note(ui, "Named game processes that pause live writes when Pause writes in games is ON, even before you link them. A foreground fullscreen app also counts as a game."));
                    ui.add_space(4.0);
                    let names = crate::core::state::game_process_names(&app.data.linked_games);
                    ui.horizontal_wrapped(|ui| {
                        for name in names.iter().take(12) {
                            let running = app.engine.processes.iter().any(|p| p == name);
                            badge(ui, name, if running { AMBER } else { MUTED });
                        }
                    });
                });
        });
    });
}
