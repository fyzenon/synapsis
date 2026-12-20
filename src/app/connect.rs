//! Chroma Connect: Razer Connect page layout with an honest status page. Game SDK takeover
//! and partner bridges are not implemented.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;

/// Real probe for the Razer Chroma SDK on this PC (files and service). Cached once per run.
fn chroma_sdk_probe() -> &'static Vec<(String, bool, String)> {
    static PROBE: std::sync::OnceLock<Vec<(String, bool, String)>> = std::sync::OnceLock::new();
    PROBE.get_or_init(|| {
        let mut out: Vec<(String, bool, String)> = Vec::new();
        for p in [
            r"C:\Program Files\Razer Chroma SDK\bin\RzChromaSDK64.dll",
            r"C:\Program Files (x86)\Razer Chroma SDK\bin\RzChromaSDK64.dll",
            r"C:\ProgramData\Razer\ChromaSDK",
        ] {
            let exists = std::path::Path::new(p).exists();
            out.push((format!("Path {p}"), exists, if exists { "present".into() } else { "not found".into() }));
        }
        for svc in ["ChromaSDKService", "Razer Chroma SDK Server"] {
            let res = std::process::Command::new("sc").args(["query", svc]).output();
            match res {
                Ok(o) => {
                    let text = String::from_utf8_lossy(&o.stdout).to_string();
                    let ok = o.status.success() && text.contains("RUNNING");
                    let state = if ok {
                        "service running".to_string()
                    } else if o.status.success() {
                        "service installed, not running".to_string()
                    } else {
                        "service not installed".to_string()
                    };
                    out.push((format!("Service {svc}"), ok, state));
                }
                Err(e) => out.push((format!("Service {svc}"), false, format!("sc failed: {e}"))),
            }
        }
        out
    })
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let _ = app;

    // --- Page heading (Razer Chroma Connect style) --------------------------
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("CHROMA CONNECT").size(24.0).strong().color(ACCENT));
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new("A new lighting ecosystem to link devices that are certified Works with Chroma, to sync effects with Razer Chroma Devices.")
                    .size(12.5)
                    .color(TEXT_DIM),
            )
            .wrap(),
        );
        ui.label(RichText::new("View supported devices").size(12.0).color(Color32::from_rgb(190, 190, 190)));
        ui.add_space(6.0);

        // Drawn Chroma badge illustration: coloured ring segments around a dark disc.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(240.0, 150.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let c = rect.center();
        let ring = [CYAN, ACCENT, AMBER, MAGENTA, PURPLE, Color32::from_rgb(255, 120, 60)];
        let steps = 72usize;
        for i in 0..steps {
            let a0 = i as f32 / steps as f32 * std::f32::consts::TAU;
            let a1 = (i as f32 + 0.85) / steps as f32 * std::f32::consts::TAU;
            let p0 = c + egui::vec2(a0.cos(), a0.sin()) * 30.0;
            let p1 = c + egui::vec2(a1.cos(), a1.sin()) * 30.0;
            let col = ring[(i * ring.len() / steps) % ring.len()];
            painter.line_segment([p0, p1], Stroke::new(5.0_f32, col));
        }
        painter.circle_filled(c, 22.0, Color32::from_rgb(8, 8, 8));
        painter.circle_stroke(c, 22.0, Stroke::new(1.5_f32, Color32::from_rgb(60, 60, 60)));
        let tri = [c + egui::vec2(0.0, -10.0), c + egui::vec2(-9.0, 7.0), c + egui::vec2(9.0, 7.0)];
        painter.add(egui::Shape::convex_polygon(tri.to_vec(), ACCENT, Stroke::NONE));
        // Small orbiting partner nodes.
        for (i, col) in [AMBER, CYAN, MAGENTA, ACCENT, PURPLE].iter().enumerate() {
            let a = i as f32 * 1.25 + 0.4;
            let p = c + egui::vec2(a.cos() * 62.0, a.sin() * 40.0);
            painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(10.0, 10.0)), CornerRadius::same(2), *col);
        }
        ui.add_space(8.0);

        // Numbered setup steps.
        let steps_text = [
            "Check if your third party RGB device is certified with the \"Works with Razer Chroma\" badge.",
            "Make sure you have installed and configured your third party RGB device's software.",
            "Enable Chroma Connect on your third party RGB device's software and its software will be displayed in this page.",
        ];
        ui.allocate_ui_with_layout(
            egui::vec2(640.0, 110.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                for (i, text) in steps_text.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
                        ui.painter().circle_stroke(dot.center(), 10.0, Stroke::new(1.6_f32, ACCENT));
                        ui.painter().text(
                            dot.center(),
                            Align2::CENTER_CENTER,
                            format!("{}", i + 1),
                            FontId::proportional(11.0),
                            ACCENT,
                        );
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(RichText::new(*text).size(12.5).color(TEXT_DIM)).wrap());
                    });
                    ui.add_space(6.0);
                }
            },
        );
    });

    ui.add_space(10.0);

    // --- Real SDK probe on this PC ------------------------------------------
    let probe = chroma_sdk_probe();
    let sdk_present = probe.iter().any(|(_, ok, _)| *ok);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "CHROMA SDK PROBE ON THIS PC", "Synapsis checked for the Razer Chroma SDK files and service before offering a bridge.");
        ui.add_space(4.0);
        for (name, ok, detail) in probe {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if *ok { "FOUND" } else { "MISSING" }).size(10.5).strong().color(if *ok { ACCENT } else { AMBER }));
                ui.label(body(format!("{name}: {detail}")));
            });
        }
        ui.add_space(6.0);
        if sdk_present {
            ui.label(body("The Chroma SDK is present on this PC. Linking a Works-with-Chroma app's colours to the headset needs the SDK event stream (ChromaSDKSetEffect / ChromaSDKUpdateEffects callbacks); that bridge is not implemented in this build."));
        } else {
            ui.label(body("The Razer Chroma SDK is not installed on this PC: no SDK DLL, no ChromaSDK folder and no Chroma SDK service. There is nothing for Synapsis to link to, so the bridge cannot be built or tested here."));
            ui.label(note(ui, "What was tried: the two Program Files SDK DLL paths, ProgramData\\Razer\\ChromaSDK, and the two Windows service names ChromaSDKService and Razer Chroma SDK Server via sc query."));
        }
        ui.add_space(6.0);
        ui.add_enabled_ui(false, |ui| {
            let mut on = false;
            razer_toggle(ui, &mut on, "Enable Chroma Connect bridge");
        });
        ui.label(RichText::new(if sdk_present { "Disabled: the SDK event bridge to partner apps is not implemented in this build." } else { "Disabled: the Razer Chroma SDK is not installed on this PC." }).size(11.0).color(AMBER));
    });

    ui.add_space(10.0);

    // --- Honest status for this clean-room build ----------------------------
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "Chroma Connect is not implemented in this build", "Synapsis does not load the Razer Chroma SDK or connect to Razer cloud services.");
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("In Razer Synapse, Chroma Connect works through the Razer Chroma SDK (a module that games and partner apps connect to), Razer cloud sign-in, and local network bridges such as Philips Hue. Synapsis is a clean-room Rust app and uses none of them: it does not load the Chroma SDK or Synapse modules, does not take lighting requests from games or partner apps, does not sign in to Razer cloud services, and does not connect to network bridges. No toggle or bridge field is shown because these features cannot work in this build.")
                    .size(12.5)
                    .color(TEXT_DIM),
            )
            .wrap(),
        );
        ui.add_space(10.0);
        divider(ui);
        ui.add_space(4.0);
        ui.label(RichText::new("WHAT WORKS LOCALLY TODAY").size(11.5).strong().color(ACCENT));
        ui.label(body("Lighting control that is real on detected Razer hardware, with no Razer software or cloud account:"));
        ui.add_space(4.0);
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

    // Keep imports used if the page sections change.
    let _ = (Frame::new(), Margin::same(0), BORDER);
}
