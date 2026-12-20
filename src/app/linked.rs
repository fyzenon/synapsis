//! Linked Games: per-game profile switching and live-write pausing.

use eframe::egui::{self, Align, Color32, ComboBox, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::{linked_game_templates, normalize_exe};
use crate::driver::LogLevel;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    // Razer Linked Games strip: GAMES is the selected green pill; DEVICES is a plain label.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.add(
            egui::Button::new(RichText::new("GAMES").size(11.5).strong().color(DARK_TEXT))
                .fill(ACCENT)
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(88.0, 28.0)),
        );
        ui.add(
            egui::Button::new(RichText::new("DEVICES").size(11.5).color(Color32::from_rgb(175, 175, 175)))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(88.0, 28.0)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("Order").size(11.0).color(MUTED));
            ui.add(
                egui::Button::new(RichText::new("Name (A - Z)").size(11.5).color(TEXT))
                    .fill(SURFACE_2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(4)
                    .min_size(egui::vec2(140.0, 28.0)),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Views").size(11.0).color(MUTED));
            ui.add(
                egui::Button::new(RichText::new("All games").size(11.5).color(TEXT))
                    .fill(SURFACE_2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(4)
                    .min_size(egui::vec2(120.0, 28.0)),
            );
        });
    });
    ui.add_space(6.0);
    ui.label(note(ui, "Switch profiles when a game starts. Each profile can also list programs that switch to it; add them on the Profiles page. Pause writes in games is optional and off by default."));
    ui.add_space(8.0);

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
    card_frame().show(ui, |ui| {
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

    // --- Game cards in a two-column grid (cover placeholder, name, profile, controls) ---------
    let games = app.data.linked_games.clone();
    let mut remove: Option<String> = None;
    if games.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            empty_state(ui, "No linked games yet", "Use a template below to add Call of Duty, Apex Legends, Fortnite or another title.");
        });
    }
    let mut row_start = 0usize;
    while row_start < games.len() {
        let row: Vec<usize> = (row_start..(row_start + 2).min(games.len())).collect();
        ui.columns(2, |cols| {
            for (slot, idx) in row.iter().enumerate() {
                game_card(app, &mut cols[slot], *idx, &mut remove);
            }
        });
        ui.add_space(6.0);
        row_start += 2;
    }
    if let Some(id) = remove {
        app.data.linked_games.retain(|g| g.id != id);
        app.dirty();
        app.info("Linked game removed.");
    }

    ui.add_space(8.0);
    // Dashed add tile that scrolls the eye to the add form below (the form stays inline and real).
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 70)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("+  ADD A GAME/PROGRAM OR DRAG AND DROP HERE").size(11.5).strong().color(MUTED));
                ui.label(note(ui, "Use the link form below: one executable per entry."));
            });
        });

    ui.add_space(12.0);

    // --- Add game form --------------------------------------------------
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "LINK A GAME", "One executable per entry. If the executable is already linked, this updates its name and profile.");
        ui.add_space(4.0);
        ui.label(note(ui, "One executable per entry. If the executable is already linked, this updates its name and profile."));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.set_width(280.0);
                ui.label(label("GAME NAME"));
                ui.add(egui::TextEdit::singleline(&mut app.linked_name).hint_text("Call of Duty").desired_width(270.0));
            });
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.set_width(280.0);
                ui.label(label("EXECUTABLE"));
                ui.add(egui::TextEdit::singleline(&mut app.linked_exe).hint_text("cod.exe").desired_width(270.0));
            });
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.set_width(260.0);
                ui.label(label("PROFILE"));
                let old_profile = app.linked_profile.clone();
                let mut sel = old_profile.clone();
                let profile_names: Vec<(String, String)> = app.data.profiles.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
                let selected_name = profile_names.iter().find(|(id, _)| *id == sel).map(|(_, n)| n.clone()).unwrap_or_else(|| "Select profile".into());
                ComboBox::from_id_salt("linked_profile_combo")
                    .selected_text(selected_name)
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in &profile_names {
                            ui.selectable_value(&mut sel, id.clone(), name);
                        }
                    });
                if sel != old_profile && profile_names.iter().any(|(id, _)| *id == sel) {
                    app.linked_profile = sel;
                }
            });
        });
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
        let profile_names: Vec<(String, String)> = app.data.profiles.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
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
        ui.label(note(ui, "Synapsis stores only the executable name. Full paths are reduced to their file name."));
    });

    // --- Active process snapshot ------------------------------------------------
    ui.add_space(12.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "GUARD WATCH LIST", "Named game processes that pause live writes when Pause writes in games is ON, even before you link them. A foreground fullscreen app also counts as a game.");
        ui.add_space(4.0);
        ui.label(note(ui, "Named game processes that pause live writes when Pause writes in games is ON, even before you link them. A foreground fullscreen app also counts as a game."));
        ui.add_space(6.0);
        let names = crate::core::state::game_process_names(&app.data.linked_games);
        ui.horizontal_wrapped(|ui| {
            for name in names.iter().take(12) {
                let running = app.engine.processes.iter().any(|p| p == name);
                badge(ui, name, if running { AMBER } else { MUTED });
            }
        });
    });
}

fn game_card(app: &mut SynapsisApp, ui: &mut egui::Ui, idx: usize, remove: &mut Option<String>) {
    let Some(game) = app.data.linked_games.get(idx).cloned() else { return };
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
    let cover_w = ui.available_width();
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, if running { Color32::from_rgb(110, 90, 42) } else { Color32::from_rgb(32, 32, 32) }))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(cover_w - 28.0);
            // Cover placeholder: dark gradient-like tile with large initials.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 96.0), egui::Sense::hover());
            let initials: String = game.name.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_ascii_uppercase();
            ui.painter().rect_filled(rect, CornerRadius::same(5), Color32::from_rgb(20, 20, 20));
            ui.painter().rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Inside);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                if initials.is_empty() { "GM".to_string() } else { initials },
                egui::FontId::proportional(30.0),
                alpha(ACCENT, 170),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&game.name).size(14.5).strong().color(TEXT));
                if running {
                    badge(ui, "RUNNING", AMBER);
                }
                if !game.enabled {
                    neutral_badge(ui, "DISABLED");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, "Remove").clicked() {
                        *remove = Some(game.id.clone());
                    }
                    if razer_toggle(ui, &mut enabled, "") {
                        if let Some(g) = app.data.linked_games.get_mut(idx) {
                            g.enabled = enabled;
                        }
                        app.dirty();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(&game.exe).size(12.0).color(CYAN).monospace());
                ui.label(RichText::new(format!("-> profile '{}'", profile_name)).size(12.0).color(MUTED));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Profile").size(12.0).color(MUTED));
                ComboBox::from_id_salt(("linked_row_profile", &game.id))
                    .selected_text(profile_name.clone())
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for p in &app.data.profiles {
                            ui.selectable_value(&mut profile_sel, p.id.clone(), &p.name);
                        }
                    });
                if profile_sel != game.profile_id {
                    profile_changed = true;
                }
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
}
