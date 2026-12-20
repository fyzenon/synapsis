//! Profiles: activation, editing, duplication, export/import and backups.

use eframe::egui::{self, Color32, Frame, CornerRadius, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::Profile;
use crate::core::model::Rgb;
use crate::core::state::{export_all, export_profile, import_all, import_profile, new_id, normalize_exe};
use crate::driver::LogLevel;

const SWATCHES: [Rgb; 8] = [
    [68, 240, 138],
    [45, 212, 239],
    [162, 104, 255],
    [255, 86, 196],
    [255, 184, 77],
    [255, 92, 108],
    [88, 130, 255],
    [236, 238, 245],
];

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut create_new = false;
    page_header(
        ui,
        "Workspace",
        "Profiles",
        "Each profile holds per-device lighting, performance, audio settings and bindings. Programs listed on a profile switch to it automatically.",
        |ui| {
            if primary_button(ui, "+ New profile").clicked() {
                create_new = true;
            }
        },
    );
    if create_new {
        let color = SWATCHES[(app.data.profiles.len() + 2) % SWATCHES.len()];
        let p = Profile::new(format!("Profile {}", app.data.profiles.len() + 1), color);
        let id = p.id.clone();
        app.data.profiles.push(p);
        app.profiles_selected = id;
        app.dirty();
        app.ok("New profile created. Rename it and adjust its devices.");
    }

    // Active profile and why it is active.
    let active_name = app.data.active_profile().name.clone();
    let auto_on = app.data.settings.auto_switch_games;
    let auto_note = if auto_on {
        "Auto-switch is ON: running program names are checked every 2 seconds with the read-only process list."
    } else {
        "Auto-switch is OFF. Turn it on in Linked Games or Settings to let program rules switch profiles."
    };
    let running_note = app
        .auto_switch
        .as_ref()
        .map(|a| {
            if a.label.eq_ignore_ascii_case(&a.program) {
                format!(" Running now: {}.", a.program)
            } else {
                format!(" Running now: {} ({}).", a.label, a.program)
            }
        })
        .unwrap_or_default();
    banner(
        ui,
        if auto_on { ACCENT } else { AMBER },
        &format!("Active profile: {active_name}"),
        &format!("Why: {} {auto_note}{running_note}", app.profile_reason),
    );
    ui.add_space(10.0);

    let exports = app.store.dir.join("exports");
    let profiles = app.data.profiles.clone();
    let selected_id = if profiles.iter().any(|p| p.id == app.profiles_selected) {
        app.profiles_selected.clone()
    } else {
        app.data.active_profile_id.clone()
    };
    let idx = app.data.profile_index(&selected_id).unwrap_or(0);
    let mut p = app.data.profiles[idx].clone();
    let mut p_changed = false;
    let mut load_clicked = false;
    let mut save_clicked = false;
    let mut copy_clicked = false;
    let mut duplicate = false;
    let mut delete = false;
    let mut export_profile_click = false;
    let mut import_profile_click = false;
    let mut export_backup_click = false;
    let mut import_backup_click = false;

    let total = ui.available_width();
    let left_w = (total * 0.32).clamp(260.0, 360.0);
    let right_w = (total - left_w - 14.0).max(420.0);

    ui.horizontal_top(|ui| {
        // --- Profile list ---------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            for prof in &profiles {
                let active = prof.id == app.data.active_profile_id;
                let is_sel = prof.id == selected_id;
                let (resp, _) = selectable_card(ui, is_sel, ("profile-card", &prof.id), |ui| {
                    ui.set_width(left_w - 30.0);
                    ui.horizontal(|ui| {
                        let (sw, _) = ui.allocate_exact_size(egui::vec2(6.0, 34.0), egui::Sense::hover());
                        ui.painter().rect_filled(sw, CornerRadius::same(3), rgb_color(prof.color));
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&prof.name).size(13.5).strong().color(TEXT));
                                if active {
                                    badge(ui, "ACTIVE", ACCENT);
                                }
                                if app.auto_switch.as_ref().map(|a| a.profile_id == prof.id).unwrap_or(false) {
                                    badge(ui, "AUTO", CYAN);
                                }
                            });
                            let linked = app.data.linked_games.iter().filter(|g| g.profile_id == prof.id).count();
                            let rules = prof.linked_apps.len() + linked;
                            ui.label(RichText::new(format!("{} device setting(s) · {} program rule(s)", prof.device_settings.len(), rules)).size(11.0).color(MUTED));
                        });
                    });
                });
                if resp.clicked() && !is_sel {
                    app.profiles_selected = prof.id.clone();
                    app.profile_new_app.clear();
                }
                ui.add_space(4.0);
            }
        });

        ui.add_space(14.0);

        // --- Detail ---------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(right_w - 36.0);
                    ui.horizontal(|ui| {
                        ui.label(h2("Profile settings"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if p.id == app.data.active_profile_id {
                                badge(ui, "ACTIVE PROFILE", ACCENT);
                            } else {
                                badge(ui, "STANDBY", MUTED);
                            }
                        });
                    });
                    ui.add_space(6.0);

                    ui.label(label("NAME"));
                    if ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(f32::INFINITY)).changed() {
                        p_changed = true;
                    }
                    ui.label(note(ui, "Rename the profile in the name field, then press Save to write it to disk."));
                    ui.add_space(4.0);
                    ui.label(label("DESCRIPTION"));
                    if ui.add(egui::TextEdit::multiline(&mut p.description).desired_rows(2).hint_text("What is this profile for?").desired_width(f32::INFINITY)).changed() {
                        p_changed = true;
                    }
                    ui.add_space(8.0);
                    ui.label(label("PROFILE COLOUR"));
                    ui.horizontal(|ui| {
                        for (i, sw) in SWATCHES.iter().enumerate() {
                            let selected = p.color == *sw;
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                            ui.painter().rect_filled(rect, CornerRadius::same(7), rgb_color(*sw));
                            if selected || resp.hovered() {
                                ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(8), Stroke::new(if selected { 2.0 } else { 1.0_f32 }, if selected { Color32::WHITE } else { alpha(Color32::WHITE, 90) }), egui::StrokeKind::Outside);
                            }
                            if resp.clicked() {
                                p.color = *sw;
                                p_changed = true;
                            }
                            let _ = i;
                        }
                        ui.color_edit_button_srgb(&mut p.color);
                    });
                    ui.add_space(10.0);
                    divider(ui);

                    ui.label(h3("Devices in this profile"));
                    let device_keys: Vec<String> = p.device_settings.keys().cloned().collect();
                    let app_devices = app.devices.clone();
                    for key in device_keys.iter().take(8) {
                        if let Some(dev) = app_devices.iter().find(|d| &d.key == key) {
                            let s = p.device_settings.get(key).unwrap();
                            ui.horizontal(|ui| {
                                badge(ui, dev.spec.category.tag(), CYAN);
                                ui.add(egui::Label::new(RichText::new(s.display_name(&dev.spec)).size(12.5).color(TEXT_DIM)).truncate());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{} · {}% · {} Hz · DPI {}", s.lighting.effect.kind.label(), s.lighting.brightness, s.performance.polling_rate, s.performance.current_dpi())).size(11.0).color(MUTED));
                                });
                            });
                        }
                    }
                    ui.label(note(ui, "Every device keeps its own lighting effect and brightness, DPI stages, polling rate, audio settings and bindings inside each profile. Profiles are saved in the app data folder."));
                    ui.add_space(10.0);
                    divider(ui);

                    ui.label(label("AUTO-SWITCH PROGRAMS"));
                    ui.label(note(ui, "When a listed program starts, this profile loads by itself. Matching uses the executable file name (for example notepad.exe), not the full path. Changes are saved automatically."));
                    ui.add_space(4.0);
                    let mut remove_app: Option<usize> = None;
                    if p.linked_apps.is_empty() {
                        ui.label(note(ui, "No programs listed for this profile yet."));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (i, exe) in p.linked_apps.iter().enumerate() {
                                Frame::new()
                                    .fill(SURFACE_2)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(exe).size(12.0).color(CYAN).monospace());
                                            if ui
                                                .add(egui::Button::new(RichText::new("x").size(11.0).color(MUTED)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE))
                                                .on_hover_text("Remove this program rule")
                                                .clicked()
                                            {
                                                remove_app = Some(i);
                                            }
                                        });
                                    });
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut app.profile_new_app).hint_text("notepad.exe").desired_width(220.0));
                        if secondary_button(ui, "Add program").clicked() {
                            if p.add_linked_app(&app.profile_new_app) {
                                app.profile_new_app.clear();
                                p_changed = true;
                            } else if app.profile_new_app.trim().is_empty() {
                                app.err("Enter a program executable name, for example notepad.exe.");
                            } else {
                                app.err(format!("'{}' is already listed for this profile.", normalize_exe(&app.profile_new_app)));
                            }
                        }
                    });
                    if let Some(i) = remove_app {
                        if i < p.linked_apps.len() {
                            p.linked_apps.remove(i);
                            p_changed = true;
                        }
                    }
                    ui.add_space(4.0);
                    let mut restore = p.restore_on_exit;
                    if toggle_chip(ui, &mut restore, "RESTORE PREVIOUS PROFILE ON EXIT: ON", "RESTORE PREVIOUS PROFILE ON EXIT: OFF") {
                        p.restore_on_exit = restore;
                        p_changed = true;
                    }
                    ui.label(note(ui, "When ON and the program exits, the profile that was active before the switch loads again with its own per-device report."));
                    if !app.data.settings.auto_switch_games {
                        ui.label(RichText::new("Auto-switch is OFF in Linked Games / Settings, so these rules do not run until you turn it on.").size(11.5).color(AMBER));
                    }
                    ui.add_space(6.0);
                    let linked: Vec<String> = app.data.linked_games.iter().filter(|g| g.profile_id == p.id).map(|g| g.name.clone()).collect();
                    if !linked.is_empty() {
                        ui.label(label("LINKED GAMES (managed on the Linked Games page)"));
                        ui.horizontal_wrapped(|ui| {
                            for g in linked {
                                badge(ui, &g.to_ascii_uppercase(), MAGENTA);
                            }
                        });
                    }
                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        let load_label = if p.id == app.data.active_profile_id {
                            "Reload profile (apply again)"
                        } else {
                            "Load profile"
                        };
                        if primary_button(ui, load_label).clicked() {
                            load_clicked = true;
                        }
                        if secondary_button(ui, "Save").clicked() {
                            save_clicked = true;
                        }
                        if p.id != app.data.active_profile_id {
                            if secondary_button(ui, "Copy current settings").clicked() {
                                copy_clicked = true;
                            }
                        }
                        if secondary_button(ui, "Duplicate").clicked() {
                            duplicate = true;
                        }
                        if profiles.len() > 1 {
                            if danger_button(ui, "Delete").clicked() {
                                delete = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(note(ui, "Load profile makes this profile active and applies its lighting, DPI stages, polling rate and audio settings to connected devices. It ends with a per-device report of sent and skipped commands."));
                });

            if let Some(report) = app.profile_report.clone() {
                ui.add_space(12.0);
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_width(right_w - 36.0);
                        ui.label(h3("Last profile load report"));
                        ui.label(note(ui, "Only commands confirmed by the OpenRazer facts table (or the Kraken V4 64-byte protocol for 0x056B/0x056C) are sent. Skipped items show why. A failure on one device does not stop the others."));
                        ui.add_space(6.0);
                        apply_report_lines(ui, &report);
                    });
            }

            ui.add_space(12.0);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(right_w - 36.0);
                    ui.label(h3("Export, import, backup"));
                    ui.label(note(ui, &format!("Files are written to {}.", exports.display())));
                    ui.label(note(ui, &format!("Profiles, per-device settings and linked games are saved in {}.", app.store.path.display())));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if secondary_button(ui, "Export this profile").clicked() {
                            export_profile_click = true;
                        }
                        if secondary_button(ui, "Import profile").clicked() {
                            import_profile_click = true;
                        }
                        if secondary_button(ui, "Export full backup").clicked() {
                            export_backup_click = true;
                        }
                        if secondary_button(ui, "Import full backup").clicked() {
                            import_backup_click = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(note(ui, "Profile export writes exports/profile.json. For import, place a profile file at exports/import-profile.json. Full backup uses exports/backup.json and exports/import-backup.json."));
                });
        });
    });

    // Name and field edits take effect immediately (rename); Save also flushes the profile to
    // disk. An empty name is kept only while typing and is normalized on Save/Copy/Load.
    if p_changed {
        app.data.profiles[idx] = p.clone();
        app.dirty();
    }
    if save_clicked {
        if p.name.trim().is_empty() {
            p.name = "Unnamed Profile".into();
        }
        app.data.profiles[idx] = p.clone();
        app.dirty();
        let path = app.store.path.clone();
        match app.store.save_now(&app.data) {
            Ok(()) => {
                let msg = format!("Profile '{}' saved to {}.", p.name, path.display());
                app.engine.log(LogLevel::Info, msg.clone());
                app.ok(msg);
            }
            Err(err) => app.err(format!("Profile '{}' was not saved to disk: {err}", p.name)),
        }
    }
    if copy_clicked {
        if p.name.trim().is_empty() {
            p.name = "Unnamed Profile".into();
        }
        app.data.profiles[idx] = p.clone();
        match app.copy_active_settings_into(&p.id) {
            Ok(count) => match app.store.save_now(&app.data) {
                Ok(()) => app.ok(format!(
                    "Copied the current settings for {count} device(s) into '{}' and saved to disk.",
                    p.name
                )),
                Err(err) => app.err(format!(
                    "Copied settings into '{}' in memory, but the file was not saved: {err}",
                    p.name
                )),
            },
            Err(err) => app.err(err),
        }
    }
    if load_clicked {
        if p.name.trim().is_empty() {
            p.name = "Unnamed Profile".into();
        }
        app.data.profiles[idx] = p.clone();
        app.profile_reason = "Loaded by hand from the Profiles page.".into();
        if let Some(report) = app.load_profile(&p.id) {
            let (sent, skipped, failed) = report.counts();
            let waiting = if app.dongle_pending.is_empty() {
                String::new()
            } else {
                format!(
                    " Waiting for a linked headset on the 0x056C dongle: {} (the full list is in the per-device report below).",
                    app.dongle_pending.join(", ")
                )
            };
            let msg = format!(
                "Profile '{}' loaded: {sent} sent, {skipped} skipped, {failed} failed.{waiting} The per-device report is below.",
                p.name
            );
            if failed > 0 {
                app.err(msg);
            } else {
                app.ok(msg);
            }
        }
    }
    if duplicate {
        let mut copy = p.clone();
        copy.id = new_id("profile");
        let base = if p.name.trim().is_empty() { "Unnamed Profile".to_string() } else { p.name.clone() };
        copy.name = format!("{base} copy");
        let id = copy.id.clone();
        app.data.profiles.push(copy);
        app.profiles_selected = id;
        app.dirty();
        app.ok("Profile duplicated.");
    }
    if delete {
        app.data.profiles.retain(|x| x.id != p.id);
        app.data.linked_games.retain(|g| g.profile_id != p.id);
        if app
            .auto_switch
            .as_ref()
            .map(|a| a.profile_id == p.id || a.previous_profile == p.id)
            .unwrap_or(false)
        {
            app.auto_switch = None;
        }
        if app.data.active_profile_id == p.id {
            let fallback = app.data.profiles.first().map(|x| x.id.clone()).unwrap_or_default();
            let fallback_name = app.data.profiles.first().map(|x| x.name.clone()).unwrap_or_default();
            app.activate_profile(&fallback);
            app.profile_reason = format!("'{}' was deleted; switched to '{}'.", p.name, fallback_name);
        }
        app.profiles_selected = app.data.active_profile_id.clone();
        app.profile_new_app.clear();
        app.dirty();
        app.info(format!("Profile '{}' deleted.", p.name));
    }

    let exports = app.store.dir.join("exports");
    if export_profile_click {
        let path = exports.join("profile.json");
        match export_profile(&path, &p) {
            Ok(()) => {
                app.engine.log(LogLevel::Info, format!("Profile '{}' exported to {}", p.name, path.display()));
                app.ok("Profile exported to exports/profile.json.");
            }
            Err(err) => app.err(err),
        }
    }
    if import_profile_click {
        let path = exports.join("import-profile.json");
        match import_profile(&path) {
            Ok(imported) => {
                let name = imported.name.clone();
                let id = imported.id.clone();
                app.data.profiles.push(imported);
                app.profiles_selected = id;
                app.dirty();
                app.ok(format!("Imported profile '{name}'."));
            }
            Err(err) => app.err(format!("{err} (Expected file: exports/{})", path.file_name().and_then(|n| n.to_str()).unwrap_or("import file"))),
        }
    }
    if export_backup_click {
        let path = exports.join("backup.json");
        match export_all(&path, &app.data) {
            Ok(()) => app.ok("Full backup exported to exports/backup.json."),
            Err(err) => app.err(err),
        }
    }
    if import_backup_click {
        let path = exports.join("import-backup.json");
        match import_all(&path) {
            Ok(loaded) => {
                app.replace_data(loaded, "Backup imported; the active profile from the backup is active.");
                app.engine.log(LogLevel::Info, "Backup imported from import-backup.json.");
                app.ok("Full backup imported.");
            }
            Err(err) => app.err(format!("{err} (Expected file: exports/{})", path.file_name().and_then(|n| n.to_str()).unwrap_or("import file"))),
        }
    }
}
