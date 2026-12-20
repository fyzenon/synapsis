//! Settings: safety policy, storage tools, about and reset.

use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::{export_all, import_all, ConnectionNotify, APP_VERSION};
use crate::driver::{self, LogLevel};

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    // Razer Settings strip: SYNAPSE is the selected green pill; GENERAL is plain label chrome.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        ui.add(
            egui::Button::new(RichText::new("SYNAPSE").size(11.5).strong().color(DARK_TEXT))
                .fill(ACCENT)
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(96.0, 28.0)),
        );
        ui.add(
            egui::Button::new(RichText::new("GENERAL").size(11.5).color(Color32::from_rgb(175, 175, 175)))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(14)
                .min_size(egui::vec2(96.0, 28.0)),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("Safety policy, local data, and how this clean-room build behaves.").size(11.5).color(MUTED));
        });
    });
    ui.add_space(8.0);

    let exports = app.store.dir.join("exports");

    // --- AUTO-LAUNCH ---------------------------------------------------------------
    section_label(ui, "AUTO-LAUNCH");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut sw = app.data.settings.start_with_windows;
        if ui.checkbox(&mut sw, RichText::new("Start Synapsis with Windows").size(12.5).color(TEXT)).changed() {
            match crate::tray::apply_autostart(sw) {
                Ok(()) => {
                    app.data.settings.start_with_windows = sw;
                    let state = if crate::tray::autostart_registered() { "registered in HKCU Run" } else { "removed from HKCU Run" };
                    app.engine.log(LogLevel::Info, format!("Settings: Start with Windows {} ({state}).", if sw { "ON" } else { "OFF" }));
                    app.dirty();
                    app.ok(if sw { "Start with Windows ON: Synapsis registered in HKCU Run." } else { "Start with Windows OFF: HKCU Run entry removed." });
                }
                Err(err) => {
                    app.engine.log(LogLevel::Warn, format!("Settings: Start with Windows failed: {err}"));
                    app.err(format!("Could not update the Windows startup entry: {err}"));
                }
            }
        }
        let mut sh = app.data.settings.start_hidden_in_tray;
        if ui.checkbox(&mut sh, RichText::new("Start hidden in the tray").size(12.5).color(TEXT)).changed() {
            app.data.settings.start_hidden_in_tray = sh;
            app.engine.log(LogLevel::Info, format!("Settings: Start hidden in the tray {}.", if sh { "ON" } else { "OFF" }));
            app.dirty();
            app.ok(if sh { "Start hidden in the tray ON: next normal launch opens only the tray icon." } else { "Start hidden in the tray OFF: next launch opens the window." });
        }
        ui.add_space(4.0);
        ui.label(note(ui, "Auto-launch and tray startup. Synapsis closes to the tray; use Exit Synapsis in the tray menu to stop it fully."));
        ui.label(note(ui, &format!("HKCU Run value: {}. An explicit --page or --hidden launch overrides the hidden-start setting for checks.", if crate::tray::autostart_registered() { "Synapsis present" } else { "not set" })));
    });

    // --- NOTIFICATIONS -------------------------------------------------------------
    section_label(ui, "NOTIFICATIONS");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "CONNECTION NOTIFICATIONS", "Short in-app notices when a headset connects or disconnects, for example Kraken V4 connected and Kraken V4 disconnected.");
        ui.add_space(4.0);
        ui.label(note(ui, "Short in-app notices when a headset connects or disconnects, for example Kraken V4 connected and Kraken V4 disconnected."));
        ui.add_space(8.0);
        let mut notify = app.data.settings.connection_notifications;
        if choice_chips(
            ui,
            &mut notify,
            &[
                (ConnectionNotify::WiredOnly, "Wired only"),
                (ConnectionNotify::WirelessOnly, "Wireless only"),
                (ConnectionNotify::Both, "Both"),
                (ConnectionNotify::Off, "None"),
            ],
        ) {
            app.data.settings.connection_notifications = notify;
            app.engine.log(
                LogLevel::Info,
                format!("Settings: connection notifications set to {}.", notify.label()),
            );
            app.dirty();
            app.ok(format!("Connection notifications: {}. Example: '{} connected'.", notify.label(), "Kraken V4"));
        }
        ui.add_space(4.0);
        ui.label(note(ui, &format!("Current setting: {}. Wired means the USB cable; wireless means the 0x056C dongle link.", notify.label())));
    });

    // --- GUARD OPTIONS -------------------------------------------------------------
    section_label(ui, "GUARD OPTIONS");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "LIVE WRITE GUARDS", "Optional switches for live HID writes. Both are off by default so lighting and macros work normally.");
        ui.add_space(4.0);
        ui.label(note(ui, "Optional switches for live HID writes. Both are off by default so lighting and macros work normally."));
        ui.add_space(8.0);

        let mut changed = false;
        let old_audio_guard = app.data.settings.audio_guard;
        let old_block_during_games = app.data.settings.block_during_games;
        let mut g = app.data.settings.audio_guard;
        if razer_toggle(ui, &mut g, "Block audio-category HID writes (optional)") {
            app.data.settings.audio_guard = g;
            changed = true;
        }
        ui.label(body(
            "Off by default so headset and speaker lighting works. When ON, HID writes to headsets, speakers and microphones are skipped, and Kraken V4 Windows audio endpoints are blocked for reading and writing.",
        ));
        ui.add_space(10.0);

        let mut b = app.data.settings.block_during_games;
        if razer_toggle(ui, &mut b, "Pause writes while games run (optional)") {
            app.data.settings.block_during_games = b;
            changed = true;
        }
        ui.label(body(
            "Off by default so lighting and macros keep working in games. When ON, live HID writes and macro output pause while a linked game, known Call of Duty process, or fullscreen foreground app is running.",
        ));
        ui.add_space(10.0);

        let mut a = app.data.settings.auto_switch_games;
        if razer_toggle(ui, &mut a, "Auto-switch programs and linked games") {
            app.data.settings.auto_switch_games = a;
            changed = true;
        }
        ui.label(body(
            "When an enabled linked game or a profile program (listed on the Profiles page) appears in the read-only process snapshot, the matching profile loads by itself with its per-device report. A profile with Restore previous profile on exit ON loads the profile that was active before when the program exits.",
        ));
        if changed {
            if app.data.settings.audio_guard != old_audio_guard
                || app.data.settings.block_during_games != old_block_during_games
            {
                // An inline audio stop message names the old guard state; clear it so no stale reason stays on screen.
                app.audio_status = None;
            }
            app.dirty();
            app.info("Settings updated.");
        }
        ui.add_space(10.0);
        banner(ui, CYAN, "Read-only scanning.", "Scanning uses SetupAPI and Toolhelp snapshots. Synapsis closes Razer apps only when you press Close App(s) in the Razer app warning, and never changes Razer services. Windows audio endpoints are written only when you press Apply to headset in a Kraken V4 base-model Audio or Mic tab; Read Windows levels is read-only. Endpoints are never written while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON.");
    });

    // --- DATA AND BACKUPS ----------------------------------------------------------
    section_label(ui, "DATA AND BACKUPS");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "DATA AND BACKUPS", "State is JSON, autosaved after edits, with a rolling .bak copy and crash recovery.");
        ui.add_space(4.0);
        ui.label(note(ui, "State is JSON, autosaved after edits, with a rolling .bak copy and crash recovery."));
        ui.add_space(6.0);
        kv_row(ui, "Data folder", &app.store.dir.display().to_string());
        kv_row(ui, "State file", &app.store.path.display().to_string());
        kv_row(ui, "Schema", &app.data.schema_version.to_string());
        kv_row(ui, "Autosave", if app.store.dirty { "Pending" } else { "Saved" });
        if let Some(err) = &app.store.last_error {
            ui.label(RichText::new(err).size(11.5).color(AMBER));
        }
        ui.add_space(10.0);
        let mut save_now = false;
        let mut export_backup = false;
        let mut import_backup = false;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Save now").clicked() {
                save_now = true;
            }
            if secondary_button(ui, "Export backup").clicked() {
                export_backup = true;
            }
            if secondary_button(ui, "Import backup").clicked() {
                import_backup = true;
            }
        });
        ui.add_space(4.0);
        ui.label(note(
            ui,
            &format!(
                "Backups go to {}. To restore elsewhere, copy a backup over exports/import-backup.json and press Import backup. Profiles have their own export/import on the Profiles page.",
                exports.display()
            ),
        ));

        // Actions run after the borrow of `exports` ends.
        if save_now {
            match app.store.save_now(&app.data) {
                Ok(()) => {
                    app.ok("State saved.");
                }
                Err(err) => app.err(err),
            }
        }
        if export_backup {
            let path = exports.join("backup.json");
            match export_all(&path, &app.data) {
                Ok(()) => {
                    app.engine.log(LogLevel::Info, format!("Backup exported to {}", path.display()));
                    app.ok("Backup exported to exports/backup.json.");
                }
                Err(err) => app.err(err),
            }
        }
        if import_backup {
            let path = exports.join("import-backup.json");
            match import_all(&path) {
                Ok(loaded) => {
                    app.replace_data(loaded, "Backup imported; the active profile from the backup is active.");
                    app.engine.log(LogLevel::Info, "Backup imported from import-backup.json.");
                    app.ok("Backup imported and saved.");
                }
                Err(err) => app.err(format!("{err} (Expected file: exports/{})", path.file_name().and_then(|n| n.to_str()).unwrap_or("import-backup.json"))),
            }
        }
    });

    // --- ABOUT ---------------------------------------------------------------------
    section_label(ui, "ABOUT");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Synapsis v{APP_VERSION}")).size(14.0).strong().color(ACCENT));
            ui.label(RichText::new("A clean-room Rust control studio. It mirrors Synapse workflows (devices, Chroma lighting, remapping, macros, audio profiles, linked games, profiles) and Chroma workflows (effects, Studio, Connect).").size(12.0).color(TEXT_DIM));
        });
        ui.add_space(6.0);
        kv_row(ui, "UI", "Rust + eframe / egui 0.31 (wgpu renderer, glow fallback)");
        kv_row(ui, "Live HID transport", if driver::platform::live_transport_supported() { "Windows (SetupAPI + HID feature reports)" } else { "Unavailable on this OS" });
        kv_row(ui, "Protocol", "90-byte feature reports with CRC; Kraken V4 64-byte report-0x02 frames; BLE v3.0 V2 frames");
        kv_row(ui, "Device catalog", &format!("{} models (OpenRazer tables + Razer manifest facts)", crate::core::catalog_count()));
        ui.add_space(8.0);
        banner(ui, AMBER, "Profile-backed areas.", "Kraken V4 audio EQ, microphone EQ, sidetone and volume/mute are live. Haptics, Chroma Connect game/partner bridges and per-app mixer routing are not implemented in this build, so they have no controls and no data here. Synapsis does not read the screen, the microphone, the audio mix or games for lighting, and has no simulated audio or screen source.");
    });

    // --- RESET ---------------------------------------------------------------------
    section_label(ui, "RESET");
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(h3("Reset application data"));
                ui.label(body(
                    "Clears Synapsis profiles, macros, Studio layers, linked games and saved toggles. A pre-reset backup is written first. Razer Synapse, Razer services and device firmware are not changed.",
                ));
                ui.add_space(8.0);
                if danger_button(ui, "Reset all Synapsis data…").clicked() {
                    app.confirm_reset = true;
                }
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(460.0);
                    ui.label(h3("Compatibility honesty"));
                    ui.label(body(
                        "The protocol layer follows public captures and the installed app's command tables. Detected devices can be edited and previewed here, and the catalog is read-only reference. Hardware writes for a specific model only work when that model accepts the matching report class. Unknown replies are logged, never guessed around.",
                    ));
                });
            });
        });
    });
}
