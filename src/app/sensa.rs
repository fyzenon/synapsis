//! Round 19: Sensa HD Haptics page. Honest page: no detected device with the
//! Sensa HD capability and no haptics command is sent.

use eframe::egui::{self, RichText};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::model::HapticSource;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let haptic_devices: Vec<String> = app
        .devices
        .iter()
        .filter(|d| d.spec.capabilities.haptics)
        .map(|d| d.spec.name.clone())
        .collect();
    let other_names: Vec<String> = app.devices.iter().map(|d| d.spec.name.clone()).collect();
    let any_haptics = !haptic_devices.is_empty();

    page_header(
        ui,
        "Chroma",
        "Sensa HD",
        "Haptics for Razer Sensa HD devices. No haptics command is sent in this build.",
        |_ui| {},
    );
    ui.add_space(8.0);

    if !any_haptics {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DETECTED SENSA HD DEVICES", "Connect a Razer Sensa HD device to get started.");
            ui.add_space(4.0);
            ui.label(body(if other_names.is_empty() {
                "No Razer device is detected.".to_string()
            } else {
                format!("Detected: {}. None has the Sensa HD capability in the device catalog. The Kraken V4 base model has no haptics command.", other_names.join(", "))
            }));
            ui.add_space(6.0);
            ui.add_enabled_ui(false, |ui| {
                let _ = secondary_button(ui, "View Razer Sensa HD devices");
            });
            ui.label(note(ui, "Disabled: this build has no Sensa HD store links."));
        });
    } else {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DETECTED SENSA HD DEVICES", "These devices report the Sensa HD capability in the catalog.");
            for name in &haptic_devices {
                ui.label(body(name.clone()));
            }
            ui.label(note(ui, "Haptics writes are not implemented in this build: no haptics HID command has been confirmed for these models, so every control below stays disabled."));
        });
    }

    ui.add_space(8.0);
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "DYNAMIC HAPTICS", "Audio-to-haptics profile controls.");
            ui.add_space(4.0);
            ui.add_enabled_ui(false, |ui| {
                let mut on = false;
                razer_toggle(ui, &mut on, "Dynamic haptics on");
            });
            ui.label(RichText::new("Disabled: no Sensa HD device with a confirmed haptics command is detected.").size(11.0).color(amber()));
            ui.add_space(4.0);
            ui.add_enabled_ui(false, |ui| {
                for src in [HapticSource::SensaGames, HapticSource::AudioToHaptics] {
                    ui.label(body(src.label()));
                    let mut on = false;
                    razer_toggle(ui, &mut on, "On");
                    let mut v = 50.0f32;
                    razer_slider(ui, &mut v, 0.0, 100.0, ui.available_width().min(260.0), "0", "100", 0);
                }
            });
        });
        card_frame().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "AUDIO-TO-HAPTICS PROFILES", "Source and strength for each audio source.");
            ui.add_space(4.0);
            ui.add_enabled_ui(false, |ui| {
                let mut level = 50.0f32;
                ui.label(label("STRENGTH"));
                razer_slider(ui, &mut level, 0.0, 100.0, ui.available_width().min(260.0), "LOW", "HIGH", 0);
                let mut sens = 50.0f32;
                ui.label(label("SENSITIVITY"));
                razer_slider(ui, &mut sens, 0.0, 100.0, ui.available_width().min(260.0), "LOW", "HIGH", 0);
            });
            ui.label(RichText::new("Disabled: no Sensa HD device with a confirmed haptics command is detected.").size(11.0).color(amber()));
            ui.add_space(4.0);
            ui.label(note(ui, "In Razer Synapse these sliders send haptics commands to a Sensa HD device. Synapsis sends nothing here and never fakes a success."));
        });
    });
}
