//! Round 19 shell pages: Gamer Room, Devices & Modules installer, Global Shortcuts.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use super::theme::*;
use super::widgets::*;
use super::{Page, SynapsisApp};
use crate::driver::LogLevel;

#[cfg(windows)]
fn key_down(vk: i32) -> bool {
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(target_os = "linux")]
fn key_down(vk: i32) -> bool {
    // Read-only evdev key state from the shared input monitor (works on X11 and Wayland).
    crate::driver::platform::key_down(vk)
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn key_down(_vk: i32) -> bool {
    false
}

fn combo_held(sc: &crate::core::state::GlobalShortcut) -> bool {
    // Each modifier must match exactly: a plain-key shortcut must not fire while Ctrl, Alt or
    // Shift is held, and a Ctrl shortcut must not fire without Ctrl.
    if sc.ctrl != key_down(0x11) || sc.alt != key_down(0x12) || sc.shift != key_down(0x10) {
        return false;
    }
    if !sc.ctrl && !sc.alt && !sc.shift {
        return false;
    }
    let key = sc.key.trim();
    let mut chars = key.chars();
    let Some(ch) = chars.next() else { return false };
    if chars.next().is_some() || !ch.is_ascii_alphabetic() {
        return false;
    }
    key_down(ch.to_ascii_uppercase() as i32)
}

/// Poll the extra global shortcuts every 100 ms.
pub fn tick_shortcuts(app: &mut SynapsisApp, ctx: &egui::Context, now: Instant) {
    if now.duration_since(app.last_shortcut_poll) < Duration::from_millis(100) {
        return;
    }
    app.last_shortcut_poll = now;
    let list = app.data.settings.global_shortcuts.clone();
    if app.shortcut_down.len() != list.len() {
        app.shortcut_down.resize(list.len(), false);
    }
    let mut seen: Vec<(bool, bool, bool, String)> = Vec::new();
    for (i, sc) in list.iter().enumerate() {
        let key_ok = sc.key.len() == 1 && sc.key.chars().all(|c| c.is_ascii_uppercase());
        let any_mod = sc.ctrl || sc.alt || sc.shift;
        let combo_key = (sc.ctrl, sc.alt, sc.shift, sc.key.to_ascii_uppercase());
        let duplicate = seen.contains(&combo_key);
        if !key_ok || !any_mod || duplicate {
            // Warned shortcuts are not active and never fire.
            app.shortcut_down[i] = false;
            continue;
        }
        seen.push(combo_key);
        let held = combo_held(sc);
        let was = app.shortcut_down[i];
        app.shortcut_down[i] = held;
        if held && !was {
            let combo = format!(
                "{}{}{}{}",
                if sc.ctrl { "Ctrl+" } else { "" },
                if sc.alt { "Alt+" } else { "" },
                if sc.shift { "Shift+" } else { "" },
                sc.key.trim().to_ascii_uppercase()
            );
            let ffmpeg_ok = app.ffmpeg_path().is_some();
            match sc.action.as_str() {
                "save_clip" if ffmpeg_ok => {
                    app.clipper.force_save_clip = true;
                    app.engine.log(LogLevel::Info, format!("Global shortcut {combo}: save clip requested."));
                }
                "toggle_record" if ffmpeg_ok => {
                    app.clipper.force_toggle_record = true;
                    app.engine.log(LogLevel::Info, format!("Global shortcut {combo}: start/stop recording requested."));
                }
                "save_clip" | "toggle_record" => {
                    // Needs FFmpeg: the feature is off until FFmpeg is set up from the tab button.
                    app.engine.log(LogLevel::Warn, format!("Global shortcut {combo}: {} not fired because FFmpeg is not set up.", action_label(&sc.action)));
                }
                "open_synapsis" => {
                    app.open_main_window(ctx);
                    app.engine.log(LogLevel::Info, format!("Global shortcut {combo}: Synapsis window opened."));
                }
                other => {
                    app.engine.log(LogLevel::Warn, format!("Global shortcut {combo}: unknown action '{other}'."));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Gamer Room
// ---------------------------------------------------------------------------

pub fn gamer_room(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    page_header(
        ui,
        "Synapse",
        "Gamer Room",
        "Room lighting for Razer Gamer Room devices (Aether lights, room sync).",
        |_ui| {},
    );
    ui.add_space(8.0);
    let devices = app.lighting_devices();
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "GAMER ROOM", "Razer Gamer Room devices: Aether lights, lamps and room sync.");
            ui.add_space(4.0);
            ui.label(body("No Razer Gamer Room device is supported in this build. Synapsis has no Aether lamp / room protocol and does not sign in to a Razer account."));
            ui.add_space(6.0);
            ui.add_enabled_ui(false, |ui| {
                let _ = secondary_button(ui, "Learn More");
                let _ = primary_button(ui, "Add room device");
            });
            ui.label(note(ui, "Disabled: Gamer Room devices are not supported and no Razer account is used."));
        });
        card_frame().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DETECTED LIGHTING DEVICES", "Lighting changes apply automatically to each device. This card lists detected Razer lighting devices.");
            ui.add_space(4.0);
            if devices.is_empty() {
                ui.label(body("No Razer lighting device is detected."));
            } else {
                for d in &devices {
                    ui.label(body(app.data.device_display_name(&d.key, &d.spec)));
                }
                ui.add_space(4.0);
                if false {
                    let mut keys: Vec<String> = Vec::new();
                    for d in &devices {
                        if !keys.contains(&d.key) {
                            keys.push(d.key.clone());
                        }
                    }
                    let mut ok_n = 0usize;
                    let mut lines: Vec<String> = Vec::new();
                    for k in &keys {
                        match app.push_lighting_key_result(k) {
                            Ok(msg) => {
                                ok_n += 1;
                                lines.push(format!("OK {msg}"));
                            }
                            Err(e) => lines.push(format!("Skipped: {e}")),
                        }
                    }
                    app.engine.log(
                        LogLevel::Info,
                        format!("Gamer Room sync: pushed lighting to {ok_n}/{} detected device(s): {}.", keys.len(), lines.join(" | ")),
                    );
                    if ok_n > 0 {
                        app.ok(format!("Lighting pushed to {ok_n} device(s)."));
                    } else {
                        app.err(format!("No device took the lighting push: {}", lines.join(" | ")));
                    }
                }
                ui.label(note(ui, "This is a real lighting push to each detected device, not a room group: Gamer Room can group several room devices, which this build does not have."));
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Devices & Modules installer
// ---------------------------------------------------------------------------

pub fn modules(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    page_header(
        ui,
        "Synapse",
        "Devices & Modules",
        "Modules built into Synapsis, and Razer modules that are not available.",
        |_ui| {},
    );
    ui.add_space(8.0);

    let installed: [(Page, &str, &str); 11] = [
        (Page::Linked, "Linked Games", "Switch profiles when a linked game starts."),
        (Page::Clips, "Game Clips", "RAM replay buffer, manual recording and clip list."),
        (Page::Effects, "Chroma Effects", "Quick effects pushed to detected devices."),
        (Page::Studio, "Chroma Studio", "Layer stack, paint tools, playback range and saved effects."),
        (Page::Visualizer, "Chroma Visualizer", "Audio-reactive lighting from WASAPI loopback."),
        (Page::ChromaApps, "Chroma Apps", "List Chroma SDK apps and pause/resume lighting."),
        (Page::Shortcuts, "Global Shortcuts", "Extra global hotkeys for clip, recording and window."),
        (Page::Macros, "Macros", "Record, preview and play live macros."),
        (Page::GamerRoom, "Gamer Room", "Room sync status page."),
        (Page::Profiles, "Profiles", "Per-profile device settings, export and import."),
        (Page::DriverLab, "Driver Lab", "HID protocol probe and safety checks."),
    ];

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "INSTALLED MODULES", "Built into this copy of Synapsis. Open a module to use it.");
        ui.add_space(4.0);
        let mut go: Option<Page> = None;
        for (page, name, desc) in installed {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(h3(name));
                    ui.label(note(ui, desc));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, "Open").clicked() {
                        go = Some(page);
                    }
                    badge(ui, "INSTALLED", accent());
                });
            });
            ui.add_space(4.0);
        }
        if let Some(p) = go {
            app.navigate(p);
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "AVAILABLE MODULES", "Razer Store modules (Alexa, Philips Hue, Exchange, third-party Chroma Connect).");
        ui.add_space(4.0);
        let unavailable = [
            ("Alexa", "Not available: needs a Razer cloud account and the Alexa Razer skill."),
            ("Philips Hue", "Not available: needs a Hue bridge on the local network and the Razer Hue module."),
            ("Exchange", "Not available: needs Razer cloud sign-in."),
            ("Chroma Connect third-party apps", "Not available: needs the Razer Chroma SDK service and Works-with-Chroma apps."),
        ];
        for (name, why) in unavailable {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(h3(name));
                    ui.label(note(ui, why));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(false, |ui| {
                        let _ = primary_button(ui, "INSTALL");
                    });
                });
            });
            ui.add_space(4.0);
        }
        ui.label(note(ui, "Disabled: Synapsis does not use Razer cloud accounts or third-party module installers."));
    });
}

// ---------------------------------------------------------------------------
// Global Shortcuts
// ---------------------------------------------------------------------------

pub fn shortcuts(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    page_header(
        ui,
        "Automation",
        "Global Shortcuts",
        "Extra global hotkeys polled while Synapsis runs, even in the background.",
        |_ui| {},
    );
    #[cfg(target_os = "linux")]
    if let Some(evdev_note) = crate::driver::platform::input_access_note() {
        ui.label(
            RichText::new(format!("Global shortcuts, clip hotkeys and macro triggers need read-only /dev/input access: {evdev_note}"))
                .size(11.5)
                .color(amber()),
        );
        ui.add_space(4.0);
    }
    // FFmpeg setup button at the top of the tab: the Save clip and Start/stop recording
    // shortcuts need FFmpeg. The button opens the FFmpeg window again.
    let ffmpeg_path = app.ffmpeg_path();
    let ffmpeg_ok = ffmpeg_path.is_some();
    ui.horizontal(|ui| {
        let tip = if ffmpeg_ok {
            "FFmpeg is available. Open the FFmpeg window to check PATH again or install a fresh copy."
        } else {
            "FFmpeg is needed for the Save clip and Start/stop recording shortcuts. Open the FFmpeg window to add it to PATH or download and install it."
        };
        if (if ffmpeg_ok { secondary_button(ui, "FFmpeg setup") } else { primary_button(ui, "Set up FFmpeg (needed)") }).on_hover_text(tip).clicked() {
            super::ffmpeg_setup::open_modal(app);
        }
        match &ffmpeg_path {
            Some(p) => ui.label(note(ui, &format!("FFmpeg: available ({})", p.display()))),
            None => ui.label(RichText::new("FFmpeg: NOT SET UP. The Save clip and Start/stop recording shortcuts are off and marked below. Open Synapsis window works.").size(11.5).color(amber())),
        };
    });
    ui.add_space(8.0);

    let mut list = app.data.settings.global_shortcuts.clone();
    let snapshot = list.clone();
    let mut changed = false;
    let mut remove: Option<usize> = None;

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "SHORTCUTS", "One letter A-Z with Ctrl, Alt and/or Shift. The clip hotkeys on the Clips page stay separate.");
        ui.add_space(4.0);
        if list.is_empty() {
            ui.label(body("No extra shortcuts yet. Add one below."));
            ui.add_space(4.0);
        }
        for (i, sc) in list.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Shortcut {}", i + 1)).size(12.5).strong().color(ink()));
                if ui.checkbox(&mut sc.ctrl, "Ctrl").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut sc.alt, "Alt").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut sc.shift, "Shift").changed() {
                    changed = true;
                }
                let mut key = sc.key.clone();
                if ui.add(egui::TextEdit::singleline(&mut key).desired_width(32.0).char_limit(1)).changed() {
                    // Only one letter A-Z is a valid shortcut key; anything else never fires.
                    sc.key = key
                        .chars()
                        .find(|c| c.is_ascii_alphabetic())
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_default();
                    changed = true;
                }
                let old_action = sc.action.clone();
                let mut action = old_action.clone();
                egui::ComboBox::from_id_salt(("sc_action", i)).selected_text(action_label(&action)).width(200.0).show_ui(ui, |ui| {
                    for (id, label) in [
                        ("save_clip", if ffmpeg_ok { "Save clip" } else { "Save clip (needs FFmpeg)" }),
                        ("toggle_record", if ffmpeg_ok { "Start/stop recording" } else { "Start/stop recording (needs FFmpeg)" }),
                        ("open_synapsis", "Open Synapsis window"),
                    ] {
                        ui.selectable_value(&mut action, id.to_string(), label);
                    }
                });
                if action != old_action {
                    sc.action = action;
                    changed = true;
                }
                if danger_button(ui, "Remove").clicked() {
                    remove = Some(i);
                }
            });
            let key_ok = sc.key.len() == 1 && sc.key.chars().all(|c| c.is_ascii_uppercase());
            let any_mod = sc.ctrl || sc.alt || sc.shift;
            let dup = snapshot[..i].iter().position(|o| {
                o.ctrl == sc.ctrl && o.alt == sc.alt && o.shift == sc.shift && !sc.key.is_empty() && o.key.eq_ignore_ascii_case(&sc.key)
            });
            if !key_ok || !any_mod {
                ui.label(RichText::new("Not active: choose at least one of Ctrl, Alt or Shift and one letter A-Z.").size(11.5).color(amber()));
            } else if let Some(j) = dup {
                ui.label(RichText::new(format!("Not active: same keys as Shortcut {}.", j + 1)).size(11.5).color(amber()));
            }
            if (sc.action == "save_clip" || sc.action == "toggle_record") && !ffmpeg_ok {
                ui.label(RichText::new(format!("Needs FFmpeg: {} is off until FFmpeg is set up (use the button at the top of this tab).", action_label(&sc.action))).size(11.5).color(amber()));
            }
        }
        ui.add_space(6.0);
        if secondary_button(ui, "+ Add shortcut").clicked() {
            list.push(crate::core::state::GlobalShortcut::default());
            changed = true;
        }
    });
    if let Some(i) = remove {
        list.remove(i);
        changed = true;
    }
    if changed {
        app.data.settings.global_shortcuts = list.clone();
        app.dirty();
    }

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "HOW IT WORKS", "Polled with GetAsyncKeyState every 100 ms.");
        ui.label(note(ui, "Each shortcut fires once when the key combination goes down. Only one letter A-Z and at least one of Ctrl, Alt or Shift is accepted; a shortcut without both shows a warning and never fires. \"Save clip\" runs the Save clip now action (it starts the replay buffer when needed and saves automatically); \"Start/stop recording\" starts or stops a manual recording; \"Open Synapsis window\" restores the window from the tray."));
    });
}

fn action_label(id: &str) -> &'static str {
    match id {
        "save_clip" => "Save clip",
        "toggle_record" => "Start/stop recording",
        "open_synapsis" => "Open Synapsis window",
        _ => "Unknown",
    }
}

// The dropdown shows the needs-FFmpeg mark next to the two clip actions when FFmpeg is
// missing (see shortcuts()); action_label stays the plain name for logs and the closed box.

// Keep theme imports used.
#[allow(dead_code)]
fn _unused() -> Color32 {
    Color32::WHITE
}
