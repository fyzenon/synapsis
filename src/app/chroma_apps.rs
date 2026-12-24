//! Round 19: Chroma Apps page.
//!
//! Lists third-party apps that control lighting through the Razer Chroma SDK
//! (process check: Chroma SDK module loaded or ChromaAppInfo.xml next to the exe),
//! shows when they pause Synapsis lighting, and lets the user resume Synapsis
//! lighting as an override or follow the app again.

use eframe::egui;

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::driver::LogLevel;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    if !cfg!(windows) {
        // The Razer Chroma SDK exists for Windows only. On Linux no third-party app can take
        // Chroma SDK control of the lighting, so this page shows the fact and no controls.
        page_header(
            ui,
            "Chroma",
            "Apps",
            "Chroma SDK apps and lighting takeover exist on Windows only.",
            |_ui| {},
        );
        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "CHROMA SDK NOT AVAILABLE ON LINUX", "The Razer Chroma SDK is a Windows library and has no Linux build, so no app can take Chroma SDK control of the lighting here.");
            ui.label(body("Synapsis keeps lighting control on Linux; there is no App Priority takeover to pause or resume and no scan runs. The Chroma Effects, Studio and Visualizer pages work with the real Linux HID devices."));
        });
        return;
    }
    page_header(
        ui,
        "Chroma",
        "Apps",
        "Apps that control lighting: each running Chroma SDK app pauses Synapsis lighting while it has control.",
        |ui| {
            if secondary_button(ui, "Scan now").clicked() {
                app.scan_companion_apps_pub();
            }
        },
    );
    if let Some(scan_note) = &app.chroma_scan_note {
        ui.label(note(ui, scan_note));
    }
    ui.add_space(8.0);

    let apps = app.chroma_apps.clone();
    let controlling = !apps.is_empty();
    let paused = controlling && !app.chroma_override;

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(
            ui,
            "APP PRIORITY",
            "A process counts when it has a Chroma SDK module loaded (RzChromaSDK64, ledextensions) or a ChromaAppInfo.xml beside its executable.",
        );
        ui.add_space(4.0);
        if apps.is_empty() {
            ui.label(h3("No Chroma SDK app is running"));
            ui.label(body("No running process controls lighting through the Chroma SDK right now. Synapsis lighting controls are enabled."));
            ui.add_space(4.0);
            ui.label(note(ui, "Each second Synapsis checks running processes for the Razer Chroma SDK module or a ChromaAppInfo.xml file. When an app starts, lighting control pauses for Synapsis and resumes when the app stops."));
        } else {
            for a in &apps {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(h3(&a.name));
                            ui.label(note(ui, &format!("PID {} · {}", a.pid, a.exe)));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if app.bridge_active && !app.chroma_override {
                                badge(ui, "BRIDGED THROUGH CHROMA CONNECT", accent());
                            } else if paused {
                                badge(ui, "CONTROLLING LIGHTING", amber());
                            } else {
                                badge(ui, "CONTROLLING · SYNAPSIS OVERRIDE ON", accent());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        }
        ui.add_space(4.0);
        divider(ui);
        ui.add_space(4.0);
        ui.label(label("LIGHTING CONTROL"));
        if !controlling {
            ui.label(body("Synapsis has lighting control. Nothing to resume."));
        } else if paused && app.bridge_active {
            ui.label(body(format!(
                "{} controls lighting through the Chroma SDK. The Chroma Connect bridge is relaying the app's Chroma Link colours to the wired Kraken V4 ({} colour events, {} HID frames). Synapsis lighting returns when the app's effect stops.",
                apps[0].name, app.bridge_events, app.bridge_frames
            )));
            if secondary_button(ui, "Resume Synapsis lighting (override, stops the relay)").clicked() {
                app.chroma_override = true;
                app.bridge_active = false;
                app.bridge_armed = false;
                if !app.bridge_target.is_empty() {
                    app.bridge_restore_pending = Some(app.bridge_target.clone());
                }
                app.engine.log(
                    LogLevel::Info,
                    format!("Chroma Apps: user resumed Synapsis lighting while {} runs (override on); Chroma Connect relay paused.", apps[0].name),
                );
                app.ok(format!("Synapsis lighting resumed while {} runs (override on).", apps[0].name));
            }
            ui.label(note(ui, "The Chroma Connect bridge (Chroma Connect page) sends the partner app's colours to the headset. Turning the override on pauses that relay."));
        } else if paused {
            ui.label(body(format!(
                "Synapsis lighting controls are paused because {} controls lighting through the Chroma SDK.",
                apps[0].name
            )));
            if primary_button(ui, "Resume Synapsis lighting (override)").clicked() {
                app.chroma_override = true;
                app.engine.log(
                    LogLevel::Info,
                    format!("Chroma Apps: user resumed Synapsis lighting while {} runs (override on).", apps[0].name),
                );
                app.ok(format!("Synapsis lighting resumed while {} runs (override on). Push lighting to send frames.", apps[0].name));
            }
            ui.label(note(ui, "Override lets Synapsis push lighting while the app runs. The app's frames are not sent through Synapsis."));
        } else {
            ui.label(body(format!(
                "Override is on: Synapsis lighting controls stay enabled while {} runs.",
                apps[0].name
            )));
            if secondary_button(ui, "Pause Synapsis lighting and follow the app again").clicked() {
                app.chroma_override = false;
                if app.engine.kraken_stream_active() {
                    app.engine.stop_kraken_stream("a Chroma SDK app took control of the lighting");
                }
                if app.viz_on {
                    app.stop_visualizer("a Chroma SDK app took control of the lighting");
                }
                app.engine.log(
                    LogLevel::Info,
                    format!("Chroma Apps: override off; Synapsis lighting is paused while {} runs.", apps[0].name),
                );
                app.ok("Synapsis lighting paused again while the Chroma SDK app runs.");
            }
        }
    });

    ui.add_space(8.0);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "CHROMA WORKSHOP", "Links from Razer's Chroma Apps page are not included: Synapsis does not open external websites from this page.");
        ui.add_enabled_ui(false, |ui| {
            let _ = secondary_button(ui, "Visit website");
        });
        ui.label(note(ui, "Disabled: this build has no Chroma Workshop store links."));
    });
}
