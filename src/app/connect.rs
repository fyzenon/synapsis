//! Round 20: Chroma Connect bridge - real subscription to the installed Chroma Connect SDK
//! (`RzChromaBroadcastAPI64.dll`). Partner colours (Chroma Link CL1..CL5) arrive as SDK event
//! notifications and Synapsis turns them into real frames for the wired Kraken V4.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::driver::chroma_bridge;
use crate::driver::LogLevel;

/// Real probe for the Chroma SDK and Chroma Connect SDK on this PC. Cached once per run.
fn chroma_sdk_probe() -> &'static Vec<(String, bool, String)> {
    static PROBE: std::sync::OnceLock<Vec<(String, bool, String)>> = std::sync::OnceLock::new();
    PROBE.get_or_init(|| {
        let mut out: Vec<(String, bool, String)> = Vec::new();
        if !cfg!(windows) {
            // The Chroma SDK and Chroma Connect SDK are Windows libraries only.
            return out;
        }
        for (label, p) in [
            ("Chroma SDK DLL", chroma_bridge::SDK_DLL_X64),
            ("Chroma Connect SDK DLL", chroma_bridge::BROADCAST_DLL_X64),
            ("Chroma Connect SDK folder", r"C:\Program Files (x86)\Razer\ChromaBroadcast"),
        ] {
            let exists = std::path::Path::new(p).exists();
            out.push((format!("{label} {p}"), exists, if exists { "present".into() } else { "not found".into() }));
        }
        for svc in ["Razer Chroma SDK Server", "Razer Chroma SDK Service"] {
            let mut sc = std::process::Command::new("sc");
            sc.args(["query", svc]);
            let res = crate::win_proc::hidden(sc).output();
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

/// Bridge version string read once from the Chroma Connect SDK registry key.
fn connect_sdk_version() -> &'static str {
    static VER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VER.get_or_init(|| {
        let out = crate::win_proc::hidden(std::process::Command::new("reg"))
            .args(["query", r"HKLM\SOFTWARE\WOW6432Node\Razer\ChromaBroadcast", "/v", "ProductVersion"])
            .output();
        match out {
            Ok(o) => {
                let t = String::from_utf8_lossy(&o.stdout).to_string();
                t.split_whitespace().last().unwrap_or("unknown").to_string()
            }
            Err(_) => "unknown".into(),
        }
    })
}

fn bridge_log_push(app: &mut SynapsisApp, line: String) {
    app.bridge_log.push(line);
    if app.bridge_log.len() > 14 {
        let drop = app.bridge_log.len() - 14;
        app.bridge_log.drain(0..drop);
    }
}

fn wired_target(app: &SynapsisApp) -> Option<String> {
    app.lighting_devices().into_iter().find(|d| d.spec.pid == 0x056B).map(|d| d.key)
}

/// Called every UI frame. Starts/stops the SDK registration, turns partner colour events into
/// LED frames, and hands lighting back to Synapsis when the partner effect ends.
pub fn bridge_tick(app: &mut SynapsisApp, ctx: &egui::Context, now: Instant) {
    let want = app.data.settings.chroma_bridge;
    if want && !app.bridge_registered {
        match chroma_bridge::start_bridge() {
            Ok(msg) => {
                app.bridge_registered = true;
                app.bridge_error = None;
                app.bridge_log.clear();
                app.engine.log(LogLevel::Info, format!("Chroma Connect bridge: ON; {msg}."));
                bridge_log_push(app, format!("Bridge ON; {msg}"));
            }
            Err(e) => {
                app.data.settings.chroma_bridge = false;
                app.bridge_error = Some(e.clone());
                app.engine.log(LogLevel::Warn, format!("Chroma Connect bridge: could not start: {e}"));
                app.err(format!("Chroma Connect bridge did not start: {e}"));
                app.dirty();
            }
        }
    }
    if !want && app.bridge_registered {
        let was_active = app.bridge_active;
        chroma_bridge::stop_bridge();
        app.bridge_registered = false;
        app.bridge_active = false;
        app.bridge_armed = false;
        app.bridge_dirty = false;
        app.bridge_colors = None;
        app.bridge_last_seq = 0;
        app.bridge_last_event_at = None;
        app.engine.log(LogLevel::Info, "Chroma Connect bridge: OFF; unregistered from the SDK.");
        bridge_log_push(app, "Bridge OFF; unregistered from the SDK".into());
        if was_active && !app.bridge_target.is_empty() {
            app.bridge_restore_pending = Some(app.bridge_target.clone());
        }
    }

    if app.bridge_registered {
        let snap = chroma_bridge::snapshot();
        app.bridge_events = snap.events;
        app.bridge_status_events = snap.status_events;
        app.bridge_live = snap.live;
        if snap.seq != app.bridge_last_seq {
            app.bridge_last_seq = snap.seq;
            app.bridge_app_specific = snap.app_specific;
            app.bridge_raw = snap.raw_colors;
            if let Some(cols) = snap.colors {
                app.bridge_colors = Some(cols);
                app.bridge_last_event_at = Some(now);
                app.bridge_dirty = true;
                if !app.bridge_active {
                    app.bridge_active = true;
                    if app.viz_on {
                        app.stop_visualizer("a Chroma Connect partner app has control");
                    }
                }
                if let Some(key) = wired_target(app) {
                    app.bridge_target = key;
                }
                let line = format!(
                    "colour event #{}: {}{}",
                    snap.seq,
                    chroma_bridge::colors_hex(&cols),
                    if snap.app_specific { " (app-specific)" } else { "" }
                );
                app.engine.log(LogLevel::Info, format!("Chroma Connect bridge: {line}."));
                bridge_log_push(app, line);
                app.bridge_error = None;
            }
        }

        if app.bridge_active {
            let fresh = app.bridge_last_event_at.map(|t| now.duration_since(t) < Duration::from_millis(2500)).unwrap_or(false);
            if fresh {
                if let Some(cols) = app.bridge_colors {
                    let keepalive_due = app.bridge_last_push.map(|t| now.duration_since(t) >= Duration::from_millis(450)).unwrap_or(true);
                    if app.bridge_dirty || keepalive_due {
                        push_bridge_frame(app, &cols, now);
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(40));
            } else {
                app.bridge_active = false;
                app.bridge_armed = false;
                app.bridge_dirty = false;
                let line = format!(
                    "partner effect ended (no colour event for 2.5 s; {} events, {} frames). Synapsis lighting returns.",
                    app.bridge_events, app.bridge_frames
                );
                app.engine.log(LogLevel::Info, format!("Chroma Connect bridge: {line}"));
                bridge_log_push(app, line);
                if !app.bridge_target.is_empty() {
                    app.bridge_restore_pending = Some(app.bridge_target.clone());
                }
            }
        }
    }

    // Return Synapsis lighting once the partner app has stopped and the takeover guard is clear.
    if let Some(key) = app.bridge_restore_pending.clone() {
        if app.chroma_apps.is_empty() && app.chroma_takeover_reason().is_none() {
            match app.push_lighting_key_result(&key) {
                Ok(msg) => {
                    app.bridge_restore_pending = None;
                    app.engine.log(LogLevel::Info, format!("Chroma Connect bridge: Synapsis lighting restored: {msg}"));
                    bridge_log_push(app, "Synapsis lighting restored on the headset".into());
                }
                Err(e) => {
                    app.engine.log(LogLevel::Warn, format!("Chroma Connect bridge: restore not sent yet: {e}"));
                    bridge_log_push(app, format!("restore not sent yet: {e}"));
                    app.bridge_restore_pending = None;
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

fn push_bridge_frame(app: &mut SynapsisApp, cols: &chroma_bridge::LinkColors, now: Instant) {
    let Some(key) = wired_target(app) else {
        app.bridge_dirty = false;
        app.bridge_last_push = Some(now);
        let msg = "No wired Kraken V4 (USB 0x056B) is connected; the bridge can only send live frames to the wired headset.".to_string();
        if app.bridge_error.as_deref() != Some(msg.as_str()) {
            app.engine.log(LogLevel::Warn, format!("Chroma Connect bridge: {msg}"));
            bridge_log_push(app, "frame not sent: no wired Kraken V4 (0x056B)".into());
            app.bridge_error = Some(msg);
        }
        return;
    };
    let Some(dev) = app.device(&key).cloned() else { return };
    let Some(iface) = app.interface_for(&key) else {
        app.bridge_error = Some("No HID interface is selected for the wired headset.".into());
        return;
    };
    let colors = chroma_bridge::link_to_ring(cols);
    let res: Result<String, String> = if !app.bridge_armed {
        match app.engine.apply_custom_colors(&dev.spec, &colors, Some(&iface), &app.data) {
            Ok(m) => {
                app.bridge_armed = true;
                Ok(m)
            }
            Err(e) => Err(e),
        }
    } else {
        app.engine.stream_kraken_frame(&dev.spec, &colors, Some(&iface), &app.data).map(|r| format!("{r} reports (64-byte Kraken frame)"))
    };
    app.bridge_dirty = false;
    app.bridge_last_push = Some(now);
    match res {
        Ok(msg) => {
            app.bridge_frames += 1;
            let line = format!("HID frame #{} -> {} (9 LEDs from CL1..CL5): {msg}", app.bridge_frames, dev.spec.name);
            app.engine.log(LogLevel::Info, format!("Chroma Connect bridge: {line}"));
            bridge_log_push(app, line);
            app.bridge_error = None;
        }
        Err(e) => {
            if app.bridge_error.as_deref() != Some(e.as_str()) {
                app.engine.log(LogLevel::Warn, format!("Chroma Connect bridge: frame not sent: {e}"));
                bridge_log_push(app, format!("frame not sent: {e}"));
                app.bridge_error = Some(e);
            }
        }
    }
}

fn rgb_color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    if !cfg!(windows) {
        // Wallpaper Engine has no Linux build and the Razer Chroma SDK / Chroma Connect SDK are
        // Windows libraries. On Linux there is no Chroma SDK takeover handling, so this page
        // shows the fact and no controls.
        page_header(
            ui,
            "Chroma",
            "Connect",
            "Chroma Connect, the Chroma SDK and Wallpaper Engine lighting takeover exist on Windows only.",
            |_ui| {},
        );
        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "NOT AVAILABLE ON LINUX", "Wallpaper Engine does not support Linux, and the Razer Chroma SDK and Chroma Connect SDK are Windows libraries, so this build has no Wallpaper Engine section and no Chroma SDK takeover handling.");
            ui.label(body("Synapsis keeps lighting control on Linux; the Chroma Effects, Studio and Visualizer pages and the Kraken V4 HID lighting work normally."));
        });
        return;
    }
    page_header(
        ui,
        "Chroma",
        "Chroma Connect",
        "Partner apps certified Works with Chroma. Synapsis subscribes to the Chroma Connect SDK event notifications and relays a partner app's colours to the wired Kraken V4.",
        |_ui| {},
    );
    ui.add_space(8.0);

    let probe = chroma_sdk_probe();
    let dll_present = chroma_bridge::dll_present();
    let sdk_present = probe.iter().any(|(_, ok, _)| *ok);

    // --- Bridge card --------------------------------------------------------
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(
            ui,
            "CHROMA CONNECT BRIDGE",
            "Subscribes with the Chroma Broadcast API (RzChromaBroadcastAPI64.dll): Init(app id), RegisterEventNotification(callback). Each BROADCAST_EFFECT event carries five Chroma Link colours (CL1..CL5) and an IsAppSpecific flag.",
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let mut on = app.data.settings.chroma_bridge;
            if dll_present {
                if razer_toggle(ui, &mut on, "Enable Chroma Connect bridge") {
                    app.data.settings.chroma_bridge = on;
                    app.dirty();
                    app.engine.log(LogLevel::Info, format!("Settings: Chroma Connect bridge {}.", if on { "ON" } else { "OFF" }));
                }
            } else {
                ui.add_enabled_ui(false, |ui| {
                    let mut off = false;
                    razer_toggle(ui, &mut off, "Enable Chroma Connect bridge");
                });
            }
            ui.label(note(ui, if dll_present {
                "ON registers Synapsis as a Chroma Connect partner listener and relays partner colours. OFF unregisters it."
            } else {
                "Disabled: the Chroma Connect SDK DLL is not installed on this PC."
            }));
        });
        if !dll_present {
            ui.label(RichText::new("Disabled: RzChromaBroadcastAPI64.dll was not found in the Razer ChromaBroadcast folder.").size(11.0).color(amber()));
        }
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            // Status
            let ui = &mut cols[0];
            ui.label(label("STATUS"));
            kv_row(ui, "SDK registration", if app.bridge_registered { "Registered (event notifications active)" } else { "Not registered" });
            kv_row(ui, "Partner app id", "MSI Mystic Light · 4E3B9618-DB98-4E59-B65E-E842C047F7C7");
            kv_row(ui, "Partner effect", if app.bridge_active { "Active: partner app wins, Synapsis relays its colours" } else { "None: Synapsis lighting is in control" });
            kv_row(ui, "Colour events received", &format!("{} (status events: {})", app.bridge_events, app.bridge_status_events));
            // The bridge only sends live frames to a wired 0x056B headset. Say so only when one is
            // really connected; a remembered target key must not claim a wired target is present.
            let wired_present = wired_target(app).is_some();
            kv_row(ui, "HID frames sent", &format!("{} -> {}", app.bridge_frames, if wired_present { "Razer Kraken V4 (Wired)" } else if app.bridge_active { "no wired Kraken V4" } else { "waiting for a partner effect" }));
            kv_row(ui, "Target", if wired_present { "Wired Kraken V4 (0x056B)" } else { "No wired Kraken V4 (0x056B) connected" });
            let fresh_age = app.bridge_last_event_at.map(|t| t.elapsed().as_secs_f32());
            kv_row(ui, "Last colour event", &match fresh_age {
                Some(a) => format!("{a:.1} s ago"),
                None => "none yet".into(),
            });
            ui.add_space(4.0);
            if let Some(err) = &app.bridge_error {
                ui.label(RichText::new(err).size(11.5).color(amber()));
            }
            ui.label(note(ui, "Partner app id: the Chroma Broadcast API accepts the Works-with-Chroma id MSI Mystic Light 4E3B9618-DB98-4E59-B65E-E842C047F7C7 on this PC (a made-up id returns error 4309). The bridge never invents a colour: each frame comes from a real SDK colour event. Frames go to the wired Kraken V4 (0x056B). If no colour event arrives for 2.5 s, the partner effect ends and Synapsis lighting returns."));
            // Live colours: 5 Chroma Link circles + the 9-LED ring Synapsis sends.
            ui.add_space(8.0);
            let ui = &mut cols[1];
            ui.label(label("LIVE PARTNER COLOURS"));
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 96.0), Sense::hover());
            let painter = ui.painter_at(rect);
            let cols_now = app.bridge_colors;
            for i in 0..5 {
                let c = cols_now.map(|c| c[i]).unwrap_or([40, 40, 40]);
                let cx = rect.left() + 18.0 + i as f32 * 38.0;
                let cy = rect.top() + 22.0;
                painter.circle_filled(egui::pos2(cx, cy), 14.0, rgb_color(c));
                painter.circle_stroke(egui::pos2(cx, cy), 14.0, Stroke::new(1.5_f32, border()));
                painter.text(egui::pos2(cx, cy + 22.0), Align2::CENTER_CENTER, format!("CL{}", i + 1), FontId::proportional(10.0), muted_fg());
            }
            let ring = cols_now.map(|c| chroma_bridge::link_to_ring(&c));
            // Fit the 9-LED ring beside the 5 Chroma Link circles on narrow (1280) layouts.
            let ring_step = ((rect.width() - 260.0) / 8.0).clamp(18.0, 30.0);
            let ring_radius = (ring_step * 0.36).clamp(7.0, 11.0);
            for z in 0..9 {
                let c = ring.as_ref().map(|r| r[z]).unwrap_or([40, 40, 40]);
                let cx = rect.left() + 240.0 + z as f32 * ring_step;
                let cy = rect.top() + 22.0;
                painter.circle_filled(egui::pos2(cx, cy), ring_radius, rgb_color(c));
                painter.circle_stroke(egui::pos2(cx, cy), ring_radius, Stroke::new(1.2_f32, border()));
                painter.text(egui::pos2(cx, cy + 20.0), Align2::CENTER_CENTER, format!("{}", z + 1), FontId::proportional(9.5), muted_fg());
            }
            painter.text(egui::pos2(rect.left() + 92.0, rect.top() + 70.0), Align2::CENTER_CENTER, "Chroma Link CL1..CL5", FontId::proportional(10.0), text_dim());
            painter.text(egui::pos2(rect.left() + 240.0 + ring_step * 4.0, rect.top() + 70.0), Align2::CENTER_CENTER, "Kraken V4 ring: 1..9", FontId::proportional(10.0), text_dim());
            ui.label(note(ui, "Ring mapping: LED1..9 = CL1 CL2 CL3 CL4 CL5 CL4 CL3 CL2 CL1. CL1 is the base colour and stays at both ends."));
            ui.add_space(4.0);
            if let Some(c) = cols_now {
                ui.label(body(format!("Last colours: {}", chroma_bridge::colors_hex(&c))));
            } else {
                ui.label(note(ui, "No partner colour event received yet."));
            }
        });
    });

    ui.add_space(8.0);
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "BRIDGE EVENT LOG", "Colour events received from the SDK and the HID frames Synapsis sent. The full log is in synapsis.log when Debug log is on (Settings > Debug Log).");
            ui.add_space(4.0);
            if app.bridge_log.is_empty() {
                ui.label(note(ui, "Nothing yet. Turn the bridge ON, then start a Chroma SDK app that sets Chroma Link colours."));
            } else {
                for line in &app.bridge_log {
                    ui.label(RichText::new(line).size(11.0).monospace().color(text_dim()));
                }
            }
        });
        card_frame().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "CHROMA SDK AND CONNECT SDK ON THIS PC", "Read-only probe run when this page opens.");
            ui.add_space(4.0);
            for (name, ok, detail) in probe {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(if *ok { "FOUND" } else { "MISSING" }).size(10.5).strong().color(if *ok { accent() } else { amber() }));
                    ui.label(body(format!("{name}: {detail}")));
                });
            }
            ui.add_space(4.0);
            kv_row(ui, "Chroma Connect SDK", connect_sdk_version());
            kv_row(ui, "Bridge DLL", chroma_bridge::BROADCAST_DLL_X64);
            if sdk_present {
                ui.label(note(ui, "The bridge uses the installed Razer Chroma Connect SDK (Chroma Broadcast API). It does not read or change Razer cloud settings."));
            } else {
                ui.label(RichText::new("Disabled: the Razer Chroma SDK is not installed on this PC.").size(11.0).color(amber()));
            }
            ui.label(note(ui, "Partner app id note: the SDK checks the id against its bundled broadcast.dat list; the Sample and Test ids are rejected with 4309, so Synapsis registers with the accepted MSI Mystic Light id (Init returns 0)."));
        });
    });
}
