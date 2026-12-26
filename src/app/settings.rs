//! Settings: safety policy, storage tools, about and reset.

use eframe::egui::{self, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::state::{export_all, import_all, ConnectionNotify, ThemeColor, ThemeDesign, APP_VERSION};
use crate::driver::{self, LogLevel};

/// Razer-style outline pill choices: selected pill has a green outline and green text.
fn outline_pills<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        for (opt, text) in options {
            let selected = *value == *opt;
            let (fill, stroke, fg) = if selected {
                (surface_2(), Stroke::new(1.2_f32, accent()), accent())
            } else {
                (soft_fill(), Stroke::new(1.0_f32, border()), text_dim())
            };
            let resp = ui.add(
                egui::Button::new(RichText::new(*text).size(11.5).strong().color(fg))
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(egui::CornerRadius::same(pill_radius()))
                    .min_size(egui::vec2(0.0, 28.0)),
            );
            if resp.clicked() && !selected {
                *value = *opt;
                changed = true;
            }
        }
    });
    changed
}

/// Short grey explanatory line that wraps inside the card without stretched word spacing.
fn card_note(ui: &mut egui::Ui, text: &str) {
    // egui columns justify wrapped rows by default; a plain left-aligned layout keeps normal
    // word spacing when a long path wraps onto the next line.
    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
        ui.add(egui::Label::new(note(ui, text)).wrap());
    });
}

fn card_gap(ui: &mut egui::Ui) {
    ui.add_space(p().card_gap_px);
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    // Razer Settings strip: plain labels (not buttons) because this build has one Settings tab.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        egui::Frame::new()
            .fill(accent())
            .corner_radius(14)
            .inner_margin(egui::Margin::symmetric(18, 6))
            .show(ui, |ui| {
                ui.label(RichText::new("SYNAPSE").size(11.5).strong().color(on_accent()));
            });
        ui.add_space(8.0);
        ui.label(RichText::new("GENERAL").size(11.5).color(tab_text()));
    });
    ui.add_space(10.0);

    // --- THEME ---------------------------------------------------------------
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(
            ui,
            "THEME",
            "Theme Design changes the layout and the look of every page, not only the colors. Synapse keeps the Razer Synapse layout: top app tabs, a second title bar and a grouped left sidebar. GHub uses the Logitech G HUB layout: left sidebar navigation with larger rounded rows, the page title inside the content area and no top bars or status bar. Adrenalin uses the AMD Adrenalin layout: one tab row across the top, no sidebar, full-width pages and a three-column device card grid on a wide window. Nvidia uses the NVIDIA App layout: a narrow left rail, a compact breadcrumb strip above the content and tighter spacing. RedDragon uses the RedDragon software layout: a title bar, a block-button left menu and a status bar. Same pages, features and controls in each design. Theme Color picks Dark, Light or System (follows the Windows app theme).",
        );
        ui.add_space(8.0);
        ui.label(label("Theme Design"));
        ui.add_space(4.0);
        let mut design = app.data.settings.theme_design;
        if outline_pills(ui, &mut design, &ThemeDesign::ALL.map(|d| (d, d.label()))) {
            app.set_theme_choice(ui.ctx(), Some(design), None);
        }
        ui.add_space(10.0);
        ui.label(label("Theme Color"));
        ui.add_space(4.0);
        let mut color = app.data.settings.theme_color;
        if outline_pills(ui, &mut color, &ThemeColor::ALL.map(|c| (c, c.label()))) {
            app.set_theme_choice(ui.ctx(), None, Some(color));
        }
        ui.add_space(6.0);
        let active = format!(
            "Active: {} design, {} color ({} palette).",
            app.data.settings.theme_design.label(),
            app.data.settings.theme_color.label(),
            if app.theme_light { "light" } else { "dark" }
        );
        card_note(ui, &active);
        if app.data.settings.theme_color == ThemeColor::System {
            card_note(ui, if cfg!(windows) { "System follows the Windows app light/dark setting and updates when the Windows theme changes, even while Synapse is focused." } else { "System follows the desktop color-scheme setting (GNOME color-scheme) and updates when it changes." });
        }
        card_note(ui, "Theme changes apply at once and are saved between runs.");
    });
    ui.add_space(p().card_gap_px);

    let exports = app.store.dir.join("exports");

    ui.columns(2, |cols| {
        // ============================ LEFT COLUMN =================================
        let ui = &mut cols[0];

        // --- AUTO-LAUNCH ---------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(
                ui,
                "AUTO-LAUNCH",
                if cfg!(windows) { "Start with Windows adds one HKCU Run entry that passes --startup. The hidden option applies only to that startup launch; opening synapsis.exe directly always shows the window. An explicit --page or --hidden launch overrides it for checks." } else { "Start at login adds one XDG autostart entry (~/.config/autostart/synapsis.desktop) that passes --startup. The hidden option applies only to that login launch; starting Synapsis directly always shows the window." },
            );
            ui.add_space(8.0);
            let mut sw = app.data.settings.start_with_windows;
            if razer_toggle(ui, &mut sw, if cfg!(windows) { "Start Synapsis with Windows" } else { "Start Synapsis at login" }) {
                match crate::tray::apply_autostart(sw) {
                    Ok(()) => {
                        app.data.settings.start_with_windows = sw;
                        let (on_state, off_state) = if cfg!(windows) { ("registered in HKCU Run", "removed from HKCU Run") } else { ("registered in ~/.config/autostart/synapsis.desktop", "removed from ~/.config/autostart") };
                        let state = if crate::tray::autostart_registered() { on_state } else { off_state };
                        app.engine.log(LogLevel::Info, format!("Settings: Start with {} {} ({state}).", if cfg!(windows) { "Windows" } else { "the desktop session" }, if sw { "ON" } else { "OFF" }));
                        app.dirty();
                        app.ok(if sw { format!("Autostart ON: Synapsis {on_state}.") } else { format!("Autostart OFF: entry {off_state}.") });
                    }
                    Err(err) => {
                        app.engine.log(LogLevel::Warn, format!("Settings: Start with Windows failed: {err}"));
                        app.err(format!("Could not update the startup entry: {err}"));
                    }
                }
            }
            ui.add_space(8.0);
            let mut sh = app.data.settings.start_hidden_in_tray;
            if razer_toggle(ui, &mut sh, "Start hidden in the tray") {
                app.data.settings.start_hidden_in_tray = sh;
                app.engine.log(LogLevel::Info, format!("Settings: Start hidden in the tray {}.", if sh { "ON" } else { "OFF" }));
                app.dirty();
                app.ok(if sh { "Start hidden in the tray ON: the login/startup launch opens only the tray icon. Starting Synapsis directly still shows the window." } else { "Start hidden in the tray OFF: the login/startup launch opens the window too." });
            }
            ui.add_space(6.0);
            card_note(ui, if cfg!(windows) || app.tray_rx.is_some() { "Synapsis closes to the tray; use Exit Synapsis in the tray menu to stop it fully." } else { "No StatusNotifier tray host was found, so Synapsis shows its own menu bar with Check For Updates and Exit Synapsis, and closing the window exits." });
            card_note(
                ui,
                &format!(
                    "{}: {}.",
                    if cfg!(windows) { "HKCU Run value" } else { "Autostart entry" },
                    if crate::tray::autostart_registered() { "Synapsis present" } else { "not set" }
                ),
            );
        });
        card_gap(ui);

        // --- NOTIFICATIONS -------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(
                ui,
                "NOTIFICATIONS",
                "Short in-app notices when a headset connects or disconnects, for example Kraken V4 connected and Kraken V4 disconnected.",
            );
            ui.add_space(6.0);
            card_note(ui, "Short in-app notices when the headset connects or disconnects.");
            ui.add_space(8.0);
            let mut notify = app.data.settings.connection_notifications;
            if outline_pills(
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
            card_note(
                ui,
                &format!(
                    "Current setting: {}. Wired means the USB cable; wireless means the 0x056C dongle link.",
                    notify.label()
                ),
            );
            ui.add_space(8.0);
            divider(ui);
            ui.add_space(4.0);
            let mut notices = app.data.settings.in_app_notices;
            if ui
                .checkbox(&mut notices, "Show in-app notifications and debug notices")
                .on_hover_text("When on, Synapsis shows short success and debug pop-up notices in the window. When off (default), only error messages are shown.")
                .changed()
            {
                app.data.settings.in_app_notices = notices;
                app.engine.log(LogLevel::Info, format!("Settings: in-app notifications set to {notices}."));
                app.dirty();
            }
            card_note(ui, "Off by default. Errors are always shown. Log lines are written to synapsis.log only when Debug log below is on.");
        });
        card_gap(ui);

        // --- DEBUG LOG -----------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(
                ui,
                "DEBUG LOG",
                "synapsis.log is written only when this switch is on. Off by default: Synapsis does not create or append synapsis.log or synapsis-frames.log, and stdout/stderr are not routed to a file. Error pop-ups still work.",
            );
            ui.add_space(8.0);
            let mut debug = app.data.settings.debug_log;
            if razer_toggle(ui, &mut debug, "Write the debug log file (synapsis.log)") {
                app.set_debug_log(debug);
            }
            ui.add_space(4.0);
            if app.data.settings.debug_log {
                card_note(ui, &format!("ON. Synapsis appends its log lines, per-frame stream lines (synapsis-frames.log) and console error output to {}. Turn the switch off to stop all log file writes at once.", app.store.dir.join("synapsis.log").display()));
            } else {
                card_note(ui, "OFF (default). No log file is created or appended by the app, the crash hook or stdout/stderr capture. Turn the switch on only for checks and support.");
            }
        });
        card_gap(ui);

        // --- GUARD OPTIONS -------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(
                ui,
                "LIVE WRITE GUARDS",
                "Optional switches for live HID writes. Both are off by default so lighting and macros work normally.",
            );
            ui.add_space(6.0);
            card_note(ui, "Optional switches for live HID writes. Both are off by default so lighting and macros work normally.");
            ui.add_space(8.0);

            let mut changed = false;
            let old_audio_guard = app.data.settings.audio_guard;
            let old_block_during_games = app.data.settings.block_during_games;
            let mut g = app.data.settings.audio_guard;
            if razer_toggle(ui, &mut g, "Block audio-category HID writes") {
                app.data.settings.audio_guard = g;
                changed = true;
            }
            card_note(
                ui,
                "When ON, HID writes to headsets, speakers and microphones are skipped, and Kraken V4 Windows audio endpoints are blocked for reading and writing.",
            );
            ui.add_space(10.0);

            let mut b = app.data.settings.block_during_games;
            if razer_toggle(ui, &mut b, "Pause writes while games run") {
                app.data.settings.block_during_games = b;
                changed = true;
            }
            card_note(
                ui,
                "When ON, live HID writes and macro output pause while a linked game, known Call of Duty process, or fullscreen foreground app is running.",
            );
            ui.add_space(10.0);

            let mut a = app.data.settings.auto_switch_games;
            if razer_toggle(ui, &mut a, "Auto-switch programs and linked games") {
                app.data.settings.auto_switch_games = a;
                changed = true;
            }
            card_note(
                ui,
                "When an enabled linked game or a profile program appears in the read-only process snapshot, the matching profile loads by itself with its per-device report. A profile with Restore previous profile on exit ON loads the profile that was active before when the program exits.",
            );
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
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("READ-ONLY SCANNING").size(10.5).strong().color(text_dim()));
                ui.add_space(2.0);
                card_note(
                    ui,
                    "Scanning uses SetupAPI and Toolhelp snapshots. Synapsis closes Razer apps only when you press Close App(s) in the Razer app warning, and never changes Razer services. Windows audio endpoints are written only by the volume slider and mute control of a Kraken V4 base-model Audio or Mic tab, automatically as soon as they change. Endpoints are never written while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON.",
                );
            });
        });

        // ============================ RIGHT COLUMN ================================
        let ui = &mut cols[1];

        // --- DATA AND BACKUPS ----------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(
                ui,
                "DATA AND BACKUPS",
                &format!(
                    "Backups go to {}. To restore elsewhere, copy a backup over exports/import-backup.json and press Import backup. Profiles have their own export/import on the Profiles page.",
                    exports.display()
                ),
            );
            ui.add_space(6.0);
            card_note(ui, "State is JSON, autosaved after edits, with a rolling .bak copy and crash recovery.");
            ui.add_space(6.0);
            kv_row(ui, "Data folder", &app.store.dir.display().to_string());
            kv_row(ui, "State file", &app.store.path.display().to_string());
            kv_row(ui, "Schema", &app.data.schema_version.to_string());
            kv_row(ui, "Autosave", if app.store.dirty { "Pending" } else { "Saved" });
            if let Some(err) = &app.store.last_error {
                ui.label(RichText::new(err).size(11.5).color(amber()));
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
            card_note(
                ui,
                &format!("Backups go to {}.", exports.display()),
            );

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
        card_gap(ui);

        // --- ABOUT ---------------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "ABOUT", "Synapsis is a clean-room Rust control studio; no Razer code or assets are reused.");
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Synapsis v{APP_VERSION}")).size(14.0).strong().color(accent()));
            card_note(
                ui,
                "A clean-room Rust control studio. It mirrors Razer Synapse workflows (devices, Chroma lighting, remapping, macros, audio profiles, linked games, profiles) and Razer Chroma workflows (effects, Studio, Connect).",
            );
            ui.add_space(6.0);
            kv_row(ui, "UI", "Rust + eframe / egui 0.31 (wgpu renderer, glow fallback)");
            kv_row(ui, "Live HID transport", if cfg!(windows) { "Windows (SetupAPI + HID feature reports)" } else if driver::platform::live_transport_supported() { "Linux (hidraw + HID feature reports)" } else { "Unavailable on this OS" });
            kv_row(ui, "Protocol", "90-byte feature reports with CRC; Kraken V4 64-byte report-0x02 frames; BLE v3.0 V2 frames");
            kv_row(ui, "Device catalog", &format!("{} models (OpenRazer tables + Razer manifest facts)", crate::core::catalog_count()));
            ui.add_space(8.0);
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("PROFILE-BACKED AREAS").size(10.5).strong().color(text_dim()));
                ui.add_space(2.0);
                card_note(
                    ui,
                    "Kraken V4 audio EQ, microphone EQ, sidetone and volume/mute are live. Haptics, Chroma Connect game/partner bridges and per-app mixer routing are not implemented in this build, so they have no controls and no data here. Synapsis does not read the screen, the microphone, the audio mix or games for lighting, and has no simulated audio or screen source.",
                );
            });
        });
        card_gap(ui);

        // --- RESET ---------------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "RESET", "A pre-reset backup is written first. Razer Synapse, Razer services and device firmware are not changed.");
            ui.add_space(6.0);
            card_note(
                ui,
                "Clears Synapsis profiles, macros, Studio layers, linked games and saved toggles. A pre-reset backup is written first. Razer Synapse, Razer services and device firmware are not changed.",
            );
            ui.add_space(8.0);
            if danger_button(ui, "Reset all Synapsis data…").clicked() {
                app.confirm_reset = true;
            }
            ui.add_space(10.0);
            divider(ui);
            ui.label(RichText::new("Compatibility honesty").size(12.5).strong().color(ink()));
            card_note(
                ui,
                "The protocol layer follows public captures and the installed app's command tables. Detected devices can be edited and previewed here, and the catalog is read-only reference. Hardware writes for a specific model only work when that model accepts the matching report class. Unknown replies are logged, never guessed around.",
            );
        });
    });

    // Round 20: Shell settings sections: Language, Release Notes, Migration, Dynamic Lighting.
    ui.add_space(16.0);
    ui.label(RichText::new("MORE SETTINGS").size(11.0).strong().color(accent()));
    ui.add_space(6.0);
    // Stacked single column: these cards hold long notes, so a narrow 1280 layout must not
    // squeeze them into overlapping side-by-side columns.
    {
        let ui = &mut *ui;
        // --- LANGUAGE -----------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "LANGUAGE", "Interface language for Synapsis.");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let mut english = app.data.settings.language == "en";
                if outline_pills(ui, &mut english, &[(true, "English")]) {
                    app.data.settings.language = "en".into();
                    app.dirty();
                }
                // Latin-script names only: the bundled font has no CJK glyphs, so CJK labels would draw as boxes.
                for name in ["Deutsch", "Français", "Español", "Português", "Italiano", "Nederlands"] {
                    ui.add_enabled_ui(false, |ui| {
                        let _ = ui.button(RichText::new(name).size(11.5).color(text_dim()));
                    });
                }
            });
            card_note(ui, "English is the only language included in this build. The other buttons are disabled: no translated text is shipped, so they would change nothing.");
            card_note(ui, &format!("Saved language: {} (only 'en' is accepted; other values reset to English on load).", app.data.settings.language));
        });
        card_gap(ui);
        // --- RELEASE NOTES ------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "RELEASE NOTES", "What changed in recent rounds of this build.");
            ui.add_space(6.0);
            for (tag, text) in [
                ("v1.1.0", "Razer Ornata V3 support: the Ornata V3 (USB 1532:02A1) is its own Razer device with 10-zone lighting, brightness and the on-board effects Off, Static, Breathing (one colour, two colours, random), Spectrum Cycling and Wave with direction. Controls its firmware has no command for stay hidden (no Studio, per-key, speed slider, remap, macros, game mode, polling, DPI or on-board profiles). Every Ornata lighting write is read back from the keyboard and compared byte for byte with what was sent (effect arguments and brightness); a write the keyboard did not apply is shown as an error that says to unplug and replug the keyboard. The Ornata Wave direction is swapped for this model: byte 0x02 runs left to right on the keys and byte 0x01 runs right to left. Other Razer keyboards, mice and headsets, the update check and the rest of the app are unchanged."),
                ("v1.0.0", "FFmpeg first-run check and window: on start Synapsis looks for ffmpeg on PATH (process PATH plus the saved user and machine PATH), in the ffmpeg folder next to the exe and in the data folder ffmpeg folder. When FFmpeg is missing a blocking window offers two choices: add FFmpeg to PATH yourself, then click Continue; or click Download and install FFmpeg (latest official Windows essentials build from gyan.dev, stored in <data>/ffmpeg/ffmpeg.exe and ffprobe.exe, folder added to the user PATH; Windows may show an admin (UAC) prompt, and if it is declined the window says to add the folder by hand). After either choice the check runs again; while it still fails the window stays and says what was found. Skip opens Synapsis without FFmpeg: the Clips tab features (replay buffer, Save clip now, Start/Stop recording, clipping settings, clip hotkeys, clip thumbnails) and the Save clip / Start-stop recording shortcuts on the Global Shortcuts tab are off and marked as needing FFmpeg; everything else works. The first-run choice (FFmpeg found/installed or skipped) is saved and the window never opens by itself again; the Set up FFmpeg / FFmpeg setup button at the top of the Clips and Global Shortcuts tabs opens it again, and when the check passes the features turn on at once. Device cards show a device picture instead of coloured squares: one small generic picture per device type (keyboard, mouse, headset, mouse dock or charging dock, mouse pad, microphone, speaker and one plain device picture for anything else), drawn in code with the current effect colours as lighting accents and bundled in the exe (no network fetch). Linux build: the same source produces the Windows synapsis.exe and a Linux AppImage with full feature parity: hidraw HID control (Kraken V4, Logitech G502 HERO, RedDragon K582RGB V2), lighting, DPI, audio endpoints through PulseAudio/PipeWire (THX V3 itself stays Windows-only and its controls are hidden on Linux), macros through uinput, read-only evdev raw input and shortcuts, tray through StatusNotifier, clips through x11grab and FFmpeg on Linux, and an AppImage updater that replaces the running AppImage after SHA-256 verification. The Windows updater keeps offering synapsis.exe only and never the AppImage; the Linux updater never touches the exe. Audit fixes: Color On Click restarts its worker if the worker channel closes, the card shows a stopped worker, the raw input start timeout joins the late thread, and the Debug log switch text is exact."),
                ("v0.9.3", "Debug log switch: synapsis.log and synapsis-frames.log are written only while Settings > Debug Log is ON; off by default, no file is created or appended by the app, the crash hook, stdout/stderr capture or background workers. Color On Key Press (RedDragon per-key page): on/off, colour, fade time. The K582RGB V2 firmware has no key-press effect and sends no key events, so Synapsis reads key down and key up with read-only Windows raw input (RIDEV_INPUTSINK; never blocks, suppresses or injects input), lights only the pressed key in the chosen colour over the per-key layout with EVision live colour frames (command 0x12, RAM only) while it is held, and fades it back over the fade time; command 0x13 ends the live stream when the last fade finishes. It keeps working while the window is hidden in the tray; the Fn key sends no key event. Color On Click (Logitech lighting page): on/off, colour, fade time. The G502 HERO firmware has no click effect, so Synapsis reads the mouse buttons with the same read-only raw input, lights the zones that list Solid in the click colour over HID++ 0x8070 live RAM, fades back at 25 Hz and restores the stored zone lighting with read-back. Both cards state which side does the work. Lower idle use: process scan every 6 s and companion scan every 30 s while idle (3 s / 12 s while a game or Razer Synapse runs; a Chroma SDK app such as a desktop wallpaper alone keeps the slow cadence), the background scan wakes the window only when its result changes, and the auto-apply check no longer clones settings every frame; a replay buffer that is only armed for games (enabled, no game running) no longer repaints the window 8 times a second (120 ms repaint only while the buffer, a recording, a pending save or an extra shortcut is active; otherwise the visible window wakes every 250 ms only to poll the clip hotkeys); scans stay paused in the tray."),
                ("v0.9.2", "Brush animation on the keyboard per-key page: Static · keyboard keeps the painted colours stored in mode 20 and sends no frames. Breathing, Fade, Wave and Spectrum are drawn by Synapsis and sent to the keyboard as EVision live colour frames (command 0x12, 128 entries, 25 fps, RAM only while Synapsis runs); Animate Speed and Animate Offset control that Synapsis animation. The keyboard firmware has no per-key animation, offset or speed: its stored modes are whole-keyboard effects plus static mode 20. Selecting a Synapsis mode switches the keyboard to Custom per-key; in another mode the page shows that the animation is paused and offers a switch button. If the keyboard reports another mode while the saved mode is already 20, a Send mode 20 to the keyboard button writes the saved look again. Ending the animation, changing mode or closing the app sends command 0x13 so the keyboard shows its stored mode 20 colours again."),
                ("v0.9.1", "Single instance during exit: a second launch that arrives while the running Synapsis is closing (tray Exit or an update restart) now takes the single-instance slot and starts normally instead of exiting with no app running. A maximized window keeps its maximized state when it is minimized, closed to the tray and reopened from the tray."),
                ("v0.9.0", "One Synapsis at a time: a named mutex stops a second launch; it opens the running window (also from the tray or a hidden --startup launch) and quits before any window, tray icon or scan is created. No blank ghost window: hide to tray uses the Desktop Window Manager cloak instead of minimize, tool-window style and taskbar removal, so no small title bar is left at the bottom-left corner and restore never blanks the screen. The keyboard per-key page lists only the 104 real keys with their names; the 22 LED slots with no key are no longer shown as numbered entries."),
                ("v0.8.0", "No black frames: the window clears to the theme background, presents finished frames with DirectX 12 and FIFO present mode, and no longer starts a 60 fps redraw burst on mouse input. The RedDragon per-key page is a real K582RGB V2 keyboard layout with key labels, real key sizes and gaps; the F-row starts at F1 and every key maps to its verified LED slot, plus the 22 extra LEDs. Click sets one key; press and drag paints every key passed over. The Devices tab uses one tidy card per device for every brand. Theme Design changes the window layout: Synapse (top app tabs, title bar, grouped side list), GHub (left sidebar and page title in the content, no top bars), Adrenalin (tab row across the top, full-width pages), Nvidia (narrow left rail and breadcrumb strip), RedDragon (title bar, block-button left menu, status bar)."),
                ("v0.7.0", "Kraken V4 features re-checked with the device: THX Spatial Audio (surround), mic noise cancellation, mic sensitivity and mic volume normalization are real THX V3 controls, each set and read back. Mic volume is set and read back on the Kraken V4 Chat capture endpoint. Game/chat balance, sidetone and headset mic mute use HID SET/GET pairs. Macros: Hold to repeat and Toggle verified with a mouse-button trigger (software-injected mouse event; see README). After a USB device-change event the app keeps HID collection capabilities, so the dongle link state stays correct. Visualizer page states what still needs the wired 0x056B headset."),
                ("v0.6.0", "MIC high-pass slider turns the filter on and writes THX SetCaptureHighpass plus HighpassHz with read-back. Save clip now and the save-clip shortcut arm the replay buffer and save a clip. Macros have real Key combo and Mouse triggers with Play once, Repeat N, Hold and Toggle modes. Profiles Add program ties a profile to an app; auto-switch loads it and restores the previous profile. Shortcut actions fire on the global hotkey. Chroma Apps Scan now lists the controlling app and locks lighting while it runs; Chroma Effects shows all 13 cards and applies each to G502 and RedDragon with read-back."),
                ("v0.5.1", "System color follows a Windows app theme change while the window is already focused; Settings card notes keep normal word spacing when a long line wraps."),
                ("Round 20", "Chroma Connect bridge (Chroma Broadcast event notifications to the wired Kraken V4), Studio saved effects on the Devices tab, saved strokes fixed, Linked Games search and drag order, Language / Release Notes / Migration / Dynamic Lighting settings, Sound tab links."),
                ("Round 19", "Chroma Apps page, Chroma Visualizer (WASAPI loopback), Studio Eraser/Line/Rect and playback range, Sensa HD page, Gamer Room, Devices & Modules, Global Shortcuts, Sound tab Volume Mixer and Game Profiles."),
                ("Round 18", "Clip list actions (open, rename, delete), storage cap cleanup, quick effects list on the Lighting tab."),
                ("Round 17", "WASAPI loopback game sound capture, capture probe, hotkey proof in a real app."),
                ("Round 16", "Game clips: replay buffer, manual recording, hotkeys, game detection."),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tag).size(11.0).strong().color(accent()));
                    ui.add(egui::Label::new(body(text)).wrap());
                });
                ui.add_space(2.0);
            }
            card_note(ui, &format!("Installed version: v{APP_VERSION}."));
        });
        card_gap(ui);
        // --- MIGRATION ----------------------------------------------------------
        let mut export_now = false;
        let mut import_now = false;
        let mut open_folder = false;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "MIGRATION", "Move Synapsis settings, profiles, Studio effects and linked games to another PC with a backup file.");
            ui.add_space(6.0);
            kv_row(ui, "Data folder", &app.store.dir.display().to_string());
            kv_row(ui, "Backup file", &exports.join("backup.json").display().to_string());
            kv_row(ui, "Restore file", &exports.join("import-backup.json").display().to_string());
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Export backup").clicked() {
                    export_now = true;
                }
                if secondary_button(ui, "Import backup").clicked() {
                    import_now = true;
                }
                if secondary_button(ui, "Open data folder").clicked() {
                    open_folder = true;
                }
                ui.add_enabled_ui(false, |ui| {
                    let _ = secondary_button(ui, "Import from Razer Synapse");
                });
            });
            card_note(ui, "To migrate: press Export backup on this PC, copy exports/backup.json to the other PC's exports/import-backup.json, then press Import backup there. Devices are detected again on the new PC.");
            card_note(ui, "'Import from Razer Synapse' is disabled: this build has no Razer Synapse profile parser and reads no Razer Synapse files.");
        });
        if export_now {
            let path = exports.join("backup.json");
            match export_all(&path, &app.data) {
                Ok(()) => {
                    app.engine.log(LogLevel::Info, format!("Migration: backup exported to {}", path.display()));
                    app.ok("Backup exported to exports/backup.json.");
                }
                Err(err) => app.err(err),
            }
        }
        if import_now {
            let path = exports.join("import-backup.json");
            match import_all(&path) {
                Ok(loaded) => {
                    app.replace_data(loaded, "Backup imported from the Migration card.");
                    app.engine.log(LogLevel::Info, "Migration: backup imported from import-backup.json.");
                    app.ok("Backup imported and saved.");
                }
                Err(err) => app.err(format!("{err} (Expected file: exports/import-backup.json)")),
            }
        }
        if open_folder {
            if let Err(e) = crate::clipper::open_in_system(&app.store.dir) {
                app.err(format!("Could not open the data folder: {e}"));
            }
            app.engine.log(LogLevel::Info, format!("Migration: opened data folder {}.", app.store.dir.display()));
        }
        card_gap(ui);
        // --- DYNAMIC LIGHTING (Windows 11 only; the card is hidden on Linux) ----
        if cfg!(windows) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DYNAMIC LIGHTING", "Windows Dynamic Lighting hands Razer lighting control to Windows 11. This build does not hand devices over.");
            ui.add_space(6.0);
            ui.add_enabled_ui(false, |ui| {
                let mut off = false;
                razer_toggle(ui, &mut off, "Hand devices to Windows Dynamic Lighting");
            });
            card_note(ui, "Disabled: this build cannot release Razer devices to Windows Dynamic Lighting. Razer lighting stays under Synapsis (Devices, Effects, Studio, Visualizer, Chroma Connect bridge).");
            ui.add_space(4.0);
            if secondary_button(ui, "Open Windows Dynamic Lighting settings").clicked() {
                let mut cmd = std::process::Command::new("explorer.exe");
                cmd.arg("ms-settings:personalization-lighting");
                let _ = crate::win_proc::hidden(cmd).spawn();
                app.engine.log(LogLevel::Info, "Opened Windows Dynamic Lighting settings (ms-settings:personalization-lighting).");
            }
            card_note(ui, "The button opens the Windows Settings page; it reads what Windows Dynamic Lighting sees and does not change Synapsis lighting.");
        });
        card_gap(ui);
        }
        // --- UPDATES -------------------------------------------------------------
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "UPDATES", if cfg!(windows) { "Synapsis checks the latest release of github.com/fyzenon/synapsis quietly at startup and can check again on demand. Release files are only the binaries (synapsis.exe on Windows, synapsis-*-x86_64.AppImage on Linux); the SHA-256 of each file is at the bottom of the release notes. A new synapsis.exe is used only when it comes from the fyzenon/synapsis release download URL and its SHA-256 matches the release checksum (from the release notes, or a .sha256 asset or asset digest when a release has one); the file must also be a Windows executable (MZ). Unsigned files from any other source are refused." } else { "Synapsis checks the latest release of github.com/fyzenon/synapsis quietly at startup and can check again on demand. Release files are only the binaries (synapsis.exe on Windows, synapsis-*-x86_64.AppImage on Linux); the SHA-256 of each file is at the bottom of the release notes. A new AppImage (synapsis-*-x86_64.AppImage) is used only when it comes from the fyzenon/synapsis release download URL and its SHA-256 matches the release checksum (from the release notes, or a .sha256 asset or asset digest when a release has one); the file must be a Linux AppImage (ELF). The running AppImage (APPIMAGE) is replaced after a backup copy is made and the executable bit is kept. Windows exe files are never downloaded on Linux. Unsigned files from any other source are refused." });
            ui.add_space(6.0);
            kv_row(ui, "Installed version", &format!("v{APP_VERSION}"));
            kv_row(ui, "Latest release check", &app.update_status);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if app.update_busy {
                    ui.add_enabled(false, egui::Button::new(RichText::new("Checking...").size(13.0)).corner_radius(7));
                } else if secondary_button(ui, "Check For Updates").on_hover_text(if cfg!(windows) { "Check GitHub for a newer release of fyzenon/synapsis. If a newer version exists, Synapsis downloads synapsis.exe, verifies its SHA-256 against the checksum in the release notes, replaces the running app and restarts." } else { "Check GitHub for a newer release of fyzenon/synapsis. If a newer version exists, Synapsis downloads synapsis-*-x86_64.AppImage, verifies its SHA-256 against the checksum in the release notes, replaces the running AppImage (backup kept until the swap is done, executable bit kept) and restarts." }).clicked() {
                    app.start_update_check(true);
                }
                ui.label(note(ui, if cfg!(windows) { "The tray icon right-click menu also has Check For Updates." } else { "The tray menu and the menu bar also have Check For Updates." }));
            });
            card_note(ui, if cfg!(windows) { "When an update is downloaded and verified, Synapsis closes, a small helper waits for the process to exit, copies the new exe over the installed copy, starts it and deletes itself. If the check or verification fails, the installed app is left unchanged and the error is shown here." } else { "When an update is downloaded and verified, the new AppImage is moved into the folder of the running AppImage (the old file is kept as <name>.old until the swap is verified, the executable bit is kept), Synapsis closes and a small helper removes the backup and starts the new AppImage. When the folder cannot be written or Synapsis does not run from an AppImage, the message says to download the new AppImage and run it by hand. If the check or verification fails, the installed AppImage is left unchanged." });
        });
    }
}
