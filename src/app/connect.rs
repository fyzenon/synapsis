//! Chroma Connect: honest status page. Game SDK takeover and partner bridges are not implemented.

use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let _ = app;
    page_header(
        ui,
        "Chroma ecosystem",
        "Chroma Connect",
        "Per-app lighting takeover and partner integrations.",
        |_ui| {},
    );

    banner(
        ui,
        AMBER,
        "Chroma Connect is not implemented in this build.",
        "In Razer Synapse, Chroma Connect works through the Razer Chroma SDK (a module that games and partner apps connect to), Razer cloud sign-in, and local network bridges such as Philips Hue. Synapsis is a clean-room Rust app and uses none of them: it does not load the Chroma SDK or Synapse modules, does not take lighting requests from games or partner apps, does not sign in to Razer cloud services, and does not connect to network bridges. No toggle or bridge field is shown because these features cannot work in this build.",
    );
    ui.add_space(10.0);

    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(h2("What works locally today"));
            ui.add_space(4.0);
            ui.label(body("Lighting control that is real on detected Razer hardware, with no Razer software or cloud account:"));
            for line in [
                "Per-device lighting on the Devices page, using only commands confirmed by the OpenRazer facts table for keyboards and mice, and the Kraken V4 64-byte protocol for 0x056B and 0x056C.",
                "Chroma Effects presets and Chroma Studio layers. A device or effect with no confirmed command is skipped with the reason on screen.",
                "Chroma Effects and Chroma Studio render presets and layers in the app and push real frames to every device with a confirmed command; skipped or failed devices are listed with the reason. All animated effects, including Wave, stream from app frames on the wired Kraken V4 at 25 fps on the held session while a lighting page is open; Static is one frame.",
                "Profiles switch by themselves when a linked game or a profile program rule starts (for example notepad.exe added on the Profiles page), with the same per-device report as a manual load, and restore the previous profile on exit when that option is ON.",
                "Macros record keys inside the Synapsis window, preview in-app, and play live through Windows SendInput (real keyboard and mouse input) when the pause-in-games guard allows it.",
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("•").size(12.0).color(ACCENT));
                    ui.add(egui::Label::new(body(line)).wrap());
                });
            }
            ui.add_space(8.0);
            ui.label(note(ui, "Game-controlled dynamic lighting, Chroma SDK effects from other apps, Razer cloud sync and smart-home bridges stay out of this build. Nothing on this page turns them on."));
        });
}
