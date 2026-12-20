//! Linked Games: per-game profile switching and live-write pausing.

use eframe::egui::{self, Align, Color32, ComboBox, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::{linked_game_templates, normalize_exe, LinkedGame};
use crate::driver::LogLevel;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    // Razer Linked Games strip: GAMES is the selected green pill; DEVICES is a plain label.
    // Wrapped left to right so the Views and Order controls never clip at 1280 width.
    ui.horizontal_wrapped(|ui| {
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
        ui.add_space(12.0);
        ui.label(RichText::new("Views").size(11.0).color(MUTED));
        ui.add(
            egui::Button::new(RichText::new("All games").size(11.5).color(TEXT))
                .fill(SURFACE_2)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(4)
                .min_size(egui::vec2(120.0, 28.0)),
        );
        ui.add_space(8.0);
        ui.label(RichText::new("Order").size(11.0).color(MUTED));
        if secondary_button(ui, "Drag to reorder · Sort A - Z").on_hover_text("Drag a card by its handle (⠿), or sort all games by name").clicked() {
            let names: std::collections::HashMap<String, String> = app.data.linked_games.iter().map(|g| (g.id.clone(), g.name.to_lowercase())).collect();
            let mut order = app.data.settings.linked_order.clone();
            order.sort_by(|a, b| names.get(a).cloned().unwrap_or_default().cmp(&names.get(b).cloned().unwrap_or_default()));
            app.data.settings.linked_order = order;
            app.dirty();
            app.engine.log(LogLevel::Info, "Linked Games: sorted A - Z.");
            app.info("Games sorted A - Z.");
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Search").size(11.0).color(MUTED));
        ui.add(egui::TextEdit::singleline(&mut app.linked_search).hint_text("Game name or executable").desired_width(210.0));
        if !app.linked_search.is_empty() && ghost_button(ui, "Clear").clicked() {
            app.linked_search.clear();
        }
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

    // --- Game cards in a two-column grid, ordered by the free drag order and filtered by search ---
    let games = app.data.linked_games.clone();
    let ids: Vec<String> = games.iter().map(|g| g.id.clone()).collect();
    {
        let mut order = app.data.settings.linked_order.clone();
        order.retain(|id| ids.contains(id));
        for id in &ids {
            if !order.contains(id) {
                order.push(id.clone());
            }
        }
        if order != app.data.settings.linked_order {
            app.data.settings.linked_order = order;
        }
    }
    let query = app.linked_search.trim().to_lowercase();
    let shown: Vec<LinkedGame> = {
        let order = app.data.settings.linked_order.clone();
        order
            .iter()
            .filter_map(|id| games.iter().find(|g| &g.id == id).cloned())
            .filter(|g| query.is_empty() || g.name.to_lowercase().contains(&query) || g.exe.to_lowercase().contains(&query))
            .collect()
    };
    let mut remove: Option<String> = None;
    if games.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            empty_state(ui, "No linked games yet", "Use a template below to add Call of Duty, Apex Legends, Fortnite or another title.");
        });
    } else if shown.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(body(format!("No linked game matches '{}'. Clear the search to see all {} games.", app.linked_search.trim(), games.len())));
        });
    }
    if !games.is_empty() {
        ui.label(note(ui, &format!("Showing {} of {} linked games.", shown.len(), games.len())));
        ui.add_space(4.0);
    }
    let mut rects: Vec<(String, egui::Rect)> = Vec::new();
    let mut handles: Vec<(String, egui::Rect)> = Vec::new();
    let mut row_start = 0usize;
    while row_start < shown.len() {
        let row: Vec<&LinkedGame> = (row_start..(row_start + 2).min(shown.len())).map(|i| &shown[i]).collect();
        ui.columns(2, |cols| {
            for (slot, game) in row.iter().enumerate() {
                game_card(app, &mut cols[slot], game, &mut remove, &mut rects, &mut handles);
            }
        });
        ui.add_space(6.0);
        row_start += 2;
    }
    // Drag start: primary button pressed on a card's drag handle. Checked from the raw pointer
    // state against the handle rects drawn this frame, so it never depends on widget drag quirks.
    if app.linked_dragging.is_none() && ui.input(|i| i.pointer.primary_pressed()) {
        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
            if let Some((id, _)) = handles.iter().find(|(_, r)| r.expand(6.0).contains(p)) {
                app.linked_dragging = Some(id.clone());
            }
        }
    }
    if let Some(drag_id) = app.linked_dragging.clone() {
        let drag_name = games.iter().find(|g| g.id == drag_id).map(|g| g.name.clone()).unwrap_or_default();
        Frame::new()
            .fill(Color32::from_rgb(24, 24, 24))
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(body(format!("Dragging '{}' — release the mouse over another game card to place it just before that card.", drag_name)));
                    if secondary_button(ui, "Cancel").clicked() {
                        app.linked_dragging = None;
                    }
                });
            });
        ui.add_space(4.0);
        let released = ui.input(|i| i.pointer.any_released());
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if app.linked_dragging.is_some() && (released || esc) {
            let pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
            if !esc {
                if let Some(p) = pos {
                    if let Some((target_id, _)) = rects.iter().find(|(id, r)| id != &drag_id && r.contains(p)) {
                        let mut order = app.data.settings.linked_order.clone();
                        order.retain(|x| x != &drag_id);
                        if let Some(t) = order.iter().position(|x| x == target_id) {
                            order.insert(t, drag_id.clone());
                        }
                        app.data.settings.linked_order = order;
                        app.dirty();
                        let target_name = games.iter().find(|g| &g.id == target_id).map(|g| g.name.clone()).unwrap_or_default();
                        app.engine.log(LogLevel::Info, format!("Linked Games: dragged '{}' before '{}' (saved order updated).", drag_name, target_name));
                        app.info(format!("'{}' moved before '{}'.", drag_name, target_name));
                    }
                }
            }
            if app.linked_dragging.as_deref() == Some(drag_id.as_str()) {
                app.linked_dragging = None;
            }
        }
    }
    if let Some(id) = remove {
        app.data.linked_games.retain(|g| g.id != id);
        app.data.settings.linked_order.retain(|x| x != &id);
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
                Some(new_id) => {
                    if !app.data.settings.linked_order.contains(&new_id) {
                        app.data.settings.linked_order.push(new_id);
                    }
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

fn game_card(
    app: &mut SynapsisApp,
    ui: &mut egui::Ui,
    game: &LinkedGame,
    remove: &mut Option<String>,
    rects: &mut Vec<(String, egui::Rect)>,
    handles: &mut Vec<(String, egui::Rect)>,
) {
    let idx = app.data.linked_games.iter().position(|g| g.id == game.id).unwrap_or(usize::MAX);
    if idx == usize::MAX {
        return;
    }
    let game = game.clone();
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
    let card_resp = Frame::new()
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
                let handle = ui.add(egui::Label::new(RichText::new("⠿").size(16.0).color(MUTED)).sense(egui::Sense::drag())).on_hover_text("Drag to reorder");
                if handle.hovered() || handle.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                handles.push((game.id.clone(), handle.rect));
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
    rects.push((game.id.clone(), card_resp.response.rect));
    if profile_changed {
        if let Some(g) = app.data.linked_games.get_mut(idx) {
            g.profile_id = profile_sel;
        }
        app.dirty();
    }
}
