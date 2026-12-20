//! Driver Lab: safety guard console, HID scan, guarded protocol tools, raw reports,
//! BLE framing tools and the live report log.

use eframe::egui::{self, Color32, ComboBox, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::model::*;
use crate::driver::protocol::*;
use crate::driver;

#[derive(Clone, Copy)]
enum LabAction {
    Info,
    Battery,
    Fw,
    Serial,
    Mode,
    DriverMode,
    Polling,
    Dpi,
    Brightness,
    Idle,
    LowBattery,
    StaticEffect,
    PushLighting,
    ApplyAudio,
}

fn fmt_res(res: Result<RazerReport, String>) -> String {
    match res {
        Ok(r) => format!(
            "status 0x{:02X} ({}) · {} byte(s)\nargs: {}",
            r.status,
            status_name(r.status),
            r.data_size,
            hex_compact(r.response_args())
        ),
        Err(e) => format!("ERROR: {e}"),
    }
}

fn run_lab_action(app: &mut SynapsisApp, action: LabAction, key: &str) {
    let Some(dev) = app.device(key).cloned() else {
        app.lab_result = "ERROR: no target device.".into();
        app.err("Select a target device first.");
        return;
    };
    let spec = dev.spec.clone();
    let tx = app.engine.tx_for(spec.pid);
    let iface = app.interface_for(key);
    let data_ref = &app.data;
    let out: String = match action {
        LabAction::Info => match app.engine.query_info(&spec, iface.as_ref(), data_ref) {
            Ok(info) => {
                if let Some(d) = app.device_mut(key) {
                    d.firmware = Some(info.firmware);
                    d.serial = Some(info.serial.clone());
                    d.device_mode = Some(info.device_mode);
                }
                format!(
                    "firmware {}.{}.{}.{}\nserial {}\ndevice mode 0x{:02X}",
                    info.firmware.0, info.firmware.1, info.firmware.2, info.firmware.3, info.serial, info.device_mode
                )
            }
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Battery => match app.engine.query_battery(&spec, iface.as_ref(), data_ref) {
            Ok((pct, charging)) => {
                if let Some(d) = app.device_mut(key) {
                    d.battery = Some((pct, charging));
                }
                format!("battery {pct}%{}", if charging { ", charging" } else { "" })
            }
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Fw => match get_firmware(tx) {
            Ok(r) => {
                let res = app.engine.send_report("Get firmware", r, iface.as_ref(), Some(&spec), data_ref);
                match res {
                    Ok(resp) => {
                        let v = decode_firmware_response(resp.response_args()).unwrap_or((0, 0, 0, 0));
                        format!("firmware {}.{}.{}.{}\n{}", v.0, v.1, v.2, v.3, fmt_res(Ok(resp)))
                    }
                    Err(e) => format!("ERROR: {e}"),
                }
            }
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Serial => match get_serial(tx) {
            Ok(r) => fmt_res(app.engine.send_report("Get serial", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Mode => match get_device_mode(tx) {
            Ok(r) => fmt_res(app.engine.send_report("Get device mode", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::DriverMode => match set_device_mode(tx, true) {
            Ok(r) => fmt_res(app.engine.send_report("Set driver mode", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Polling => match set_polling_rate(tx, 1000) {
            Ok(r) => fmt_res(app.engine.send_report("Set polling 1000 Hz", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Dpi => match set_dpi(tx, 0x01, 1600, 1600) {
            Ok(r) => fmt_res(app.engine.send_report("Set DPI 1600", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::Brightness => {
            let report = if spec.capabilities.per_key || spec.category == DeviceCategory::Headset {
                set_brightness_extended(tx, 0, 0, 128)
            } else {
                set_brightness_standard(tx, 0, 0, 128)
            };
            match report {
                Ok(r) => fmt_res(app.engine.send_report("Set brightness 50%", r, iface.as_ref(), Some(&spec), data_ref)),
                Err(e) => format!("ERROR: {e}"),
            }
        }
        LabAction::Idle => match set_idle_time(tx, 300) {
            Ok(r) => fmt_res(app.engine.send_report("Set idle 300 s", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::LowBattery => match set_low_battery_threshold(tx, 20) {
            Ok(r) => fmt_res(app.engine.send_report("Set low battery 20%", r, iface.as_ref(), Some(&spec), data_ref)),
            Err(e) => format!("ERROR: {e}"),
        },
        LabAction::StaticEffect => {
            let fx = EffectSpec::preset(EffectKind::Static).with_color([68, 240, 138]);
            let report = if spec.capabilities.per_key || spec.category == DeviceCategory::Headset || spec.category == DeviceCategory::Mousepad {
                set_effect_extended(tx, 0, 0, &fx)
            } else {
                set_effect_standard(tx, &fx)
            };
            match report {
                Ok(r) => fmt_res(app.engine.send_report("Send static effect (green)", r, iface.as_ref(), Some(&spec), data_ref)),
                Err(e) => format!("ERROR: {e}"),
            }
        }
        LabAction::PushLighting => {
            let settings = app.data.settings_for_device(key, &spec).clone();
            let data_ref = &app.data;
            match app.engine.apply_lighting(&spec, &settings, iface.as_ref(), data_ref) {
                Ok(msg) => format!("OK: {msg}"),
                Err(e) => format!("ERROR: {e}"),
            }
        }
        LabAction::ApplyAudio => match app.push_audio_hid_only_result(key) {
            Ok(msg) => format!("OK: {msg}"),
            Err(e) => format!("ERROR: {e}"),
        },
    };
    app.lab_result = out;
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut rescan = false;

    page_header(
        ui,
        "Protocol and safety",
        "Driver Lab",
        "Inspect the guard, review scanned HID interfaces, run guarded commands and read every report byte.",
        |ui| {
            if secondary_button(ui, "Rescan HID").clicked() {
                rescan = true;
            }
        },
    );

    if app.devices.is_empty() {
        banner(
            ui,
            AMBER,
            "No Razer device found.",
            "Lab actions need a target. Connect a Razer device and press Rescan HID. The guard summary and read-only HID scan below stay available.",
        );
        ui.add_space(8.0);
    }

    // --- Guard summary ---------------------------------------------------------
    let live = app.engine.safety.mode() == driver::EngineMode::LiveArmed;
    let rows = driver::safety_summary(&app.engine, &app.data);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(h2("Connection and guard"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, if live { "LIVE MODE" } else { "OFFLINE" }, if live { ACCENT } else { AMBER });
                });
            });
            ui.label(note(ui, "Live mode sends HID reports to detected Razer devices. Optional switches in Settings can pause writes during games or block audio-category HID writes. Windows audio endpoints are opened only by the Kraken V4 Audio tab, and never while a linked game, known Call of Duty process, or fullscreen foreground app is detected, or Audio Guard is ON."));
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                for (i, (label, ok, note)) in rows.iter().enumerate() {
                    let ui = &mut cols[i % 2];
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, if *ok { ACCENT } else { AMBER });
                        ui.add_sized([150.0, 20.0], egui::Label::new(RichText::new(label).size(12.5).strong().color(TEXT)));
                        ui.add(egui::Label::new(RichText::new(note).size(11.5).color(if *ok { TEXT_DIM } else { AMBER })).truncate());
                    });
                }
            });
        });
    if rescan {
        app.rescan();
    }

    ui.add_space(12.0);

    // Target selector
    let devices = app.devices.clone();
    if !devices.iter().any(|d| d.key == app.lab_target) {
        if let Some(first) = devices.first() {
            app.lab_target = first.key.clone();
        }
    }
    Frame::new()
        .fill(Color32::from_rgb(12, 18, 28))
        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(label("LAB TARGET"));
                if devices.is_empty() {
                    ui.label(RichText::new("No Razer target detected").size(12.5).color(AMBER));
                } else {
                    let sel_name = devices.iter().find(|d| d.key == app.lab_target).map(|d| format!("{} · {}", app.data.device_display_name(&d.key, &d.spec), d.spec.pid_label())).unwrap_or_else(|| "No device".into());
                    let mut sel = app.lab_target.clone();
                    ComboBox::from_id_salt("lab_target").selected_text(sel_name).width(320.0).show_ui(ui, |ui| {
                        for d in &devices {
                            ui.selectable_value(&mut sel, d.key.clone(), format!("{} · {} · {}", app.data.device_display_name(&d.key, &d.spec), d.spec.pid_label(), d.origin.label()));
                        }
                    });
                    if sel != app.lab_target {
                        app.lab_target = sel;
                    }
                }
                if let Some(d) = devices.iter().find(|d| d.key == app.lab_target) {
                    badge(ui, d.spec.category.tag(), CYAN);
                    if d.origin == DeviceOrigin::Detected {
                        badge(ui, "LIVE PATH AVAILABLE", ACCENT);
                    }
                    if d.spec.category.is_audio() && app.data.settings.audio_guard {
                        badge(ui, "AUDIO GUARD ON", AMBER);
                    }
                }
                ui.label(note(ui, "Every report is logged with its bytes and the device reply."));
            });
        });

    ui.add_space(12.0);

    let k64_target = app.device(&app.lab_target).map(|d| driver::k64_pid_supported(d.spec.pid)).unwrap_or(false);
    let has_target = !devices.is_empty() && app.device(&app.lab_target).is_some();
    let no_target_reason = "No Razer target detected. Connect a Razer device and press Rescan HID.";
    let total_w = ui.available_width();
    let left_w = (total_w * 0.46).clamp(360.0, 560.0);
    let right_w = (total_w - left_w - 14.0).max(380.0);
    let mut action: Option<LabAction> = None;
    let mut raw_send = false;

    ui.horizontal_top(|ui| {
        // --- Quick commands -----------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(left_w - 32.0);
                    ui.label(h3("Quick commands"));
                    ui.label(note(ui, if k64_target { "Kraken V4 target: each button sends a real 64-byte frame or query to the selected interface." } else { "Each button builds one real report and sends it to the target device's HID interface." }));
                    ui.add_space(6.0);
                    let buttons: Vec<(&str, LabAction)> = if k64_target {
                        vec![
                            ("Query info", LabAction::Info),
                            ("Read battery", LabAction::Battery),
                            ("Push current lighting", LabAction::PushLighting),
                            ("Send current audio settings", LabAction::ApplyAudio),
                        ]
                    } else {
                        vec![
                            ("Query info", LabAction::Info),
                            ("Read battery", LabAction::Battery),
                            ("Get firmware (0x00/0x81)", LabAction::Fw),
                            ("Get serial (0x00/0x82)", LabAction::Serial),
                            ("Get device mode (0x00/0x84)", LabAction::Mode),
                            ("Set driver mode (0x00/0x04)", LabAction::DriverMode),
                            ("Set polling 1000 Hz (0x00/0x05)", LabAction::Polling),
                            ("Set DPI 1600 (0x04/0x05)", LabAction::Dpi),
                            ("Set brightness 50% (0x03/0x03)", LabAction::Brightness),
                            ("Set idle 300 s (0x07/0x03)", LabAction::Idle),
                            ("Low battery 20% (0x07/0x01)", LabAction::LowBattery),
                            ("Send static effect (green)", LabAction::StaticEffect),
                        ]
                    };
                    for (label, act) in buttons {
                        let resp = ui.add_enabled(has_target, egui::Button::new(RichText::new(format!(">  {label}")).size(12.0).color(TEXT_DIM)).fill(SURFACE_2).stroke(Stroke::new(1.0_f32, BORDER_SOFT)).corner_radius(7).min_size(egui::vec2(ui.available_width(), 30.0)));
                        let resp = if has_target { resp } else { resp.on_disabled_hover_text(no_target_reason) };
                        if resp.clicked() {
                            action = Some(act);
                        }
                    }
                    if !has_target {
                        ui.label(RichText::new(no_target_reason).size(11.0).color(AMBER));
                    }
                    ui.add_space(6.0);
                    ui.label(label("LAST COMMAND RESULT"));
                    Frame::new()
                        .fill(Color32::from_rgb(8, 12, 19))
                        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(egui::Label::new(RichText::new(&app.lab_result).size(11.5).color(TEXT_DIM).monospace()).selectable(true));
                        });
                });
        });

        ui.add_space(14.0);

        // --- Raw report builder ---------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    if k64_target {
                        ui.label(h3("Raw report builder"));
                        banner(ui, AMBER, "Legacy 90-byte builder is not used on Kraken V4.", "Kraken V4 lighting, queries and audio use 64-byte report-0x02 frames (class, command, data size, value, XOR checksum). No 90-byte report is built or sent to this target. Use the quick commands here, or the Lighting and Audio tabs, for real frames.");
                    } else {
                    ui.label(h3("Raw report builder"));
                    ui.label(note(ui, "90-byte USB HID feature report: status, transaction ID, remaining packets, protocol, data size, class, command, 80 argument bytes, CRC."));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label("TX ID"));
                        let _labels = ["Auto", "0xFF", "0x3F", "0x1F", "0x9F"];
                        let current = match app.lab_tx {
                            None => "Auto",
                            Some(0xFF) => "0xFF",
                            Some(0x3F) => "0x3F",
                            Some(0x1F) => "0x1F",
                            Some(0x9F) => "0x9F",
                            Some(_) => "Auto",
                        };
                        ComboBox::from_id_salt("lab_tx").selected_text(current).width(80.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.lab_tx, None, "Auto");
                            ui.selectable_value(&mut app.lab_tx, Some(0xFF), "0xFF (legacy)");
                            ui.selectable_value(&mut app.lab_tx, Some(0x3F), "0x3F (mid)");
                            ui.selectable_value(&mut app.lab_tx, Some(0x1F), "0x1F (modern)");
                            ui.selectable_value(&mut app.lab_tx, Some(0x9F), "0x9F (wireless keyboard)");
                        });
                        ui.label(label("CLASS"));
                        ui.add(egui::TextEdit::singleline(&mut app.lab_class).desired_width(46.0));
                        ui.label(label("COMMAND"));
                        ui.add(egui::TextEdit::singleline(&mut app.lab_cmd).desired_width(46.0));
                    });
                    ui.add_space(2.0);
                    ui.label(label("ARGUMENTS (HEX BYTES)"));
                    ui.add(egui::TextEdit::singleline(&mut app.lab_args).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                    ui.add_space(6.0);

                    let auto_tx = app.device(&app.lab_target).map(|d| app.engine.tx_for(d.spec.pid)).unwrap_or(0xFF);
                    let tx = app.lab_tx.unwrap_or(auto_tx);
                    let parse_byte = |s: &str| -> Option<u8> {
                        let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
                        u8::from_str_radix(t, 16).ok()
                    };
                    let preview = (|| -> Result<RazerReport, String> {
                        let class = parse_byte(&app.lab_class).ok_or_else(|| "Class must be two hex digits, e.g. 0F.".to_string())?;
                        let cmd = parse_byte(&app.lab_cmd).ok_or_else(|| "Command must be two hex digits, e.g. 02.".to_string())?;
                        let args = parse_hex(&app.lab_args)?;
                        RazerReport::request(tx, class, cmd, &args)
                    })();
                    ui.label(label("PREVIEW"));
                    Frame::new()
                        .fill(Color32::from_rgb(8, 12, 19))
                        .stroke(Stroke::new(1.0_f32, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            match &preview {
                                Ok(rep) => {
                                    let bytes = rep.to_bytes();
                                    kv_row(ui, "TX ID", &format!("0x{:02X} (auto: 0x{auto_tx:02X})", rep.transaction_id));
                                    kv_row(ui, "Data size", &format!("{} byte(s)", rep.data_size));
                                    kv_row(ui, "CRC (XOR 2..87)", &format!("0x{:02X}", rep.crc));
                                    ui.label(RichText::new(format!("head: {}", hex_compact(&bytes[..16.min(bytes.len())]))).size(11.0).color(TEXT_DIM).monospace());
                                    ui.label(RichText::new(format!("crc byte 88 = {:02x} · reserved = {:02x}", bytes[88], bytes[89])).size(11.0).color(MUTED).monospace());
                                }
                                Err(e) => {
                                    ui.label(RichText::new(format!("Cannot build report: {e}")).size(11.5).color(AMBER));
                                }
                            }
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if primary_button_with(ui, "Send report", has_target, no_target_reason).clicked() {
                            raw_send = true;
                        }
                        ui.label(note(ui, if has_target { "Uses the target device above. Guard rules apply." } else { no_target_reason }));
                    });
                    }
                });

            ui.add_space(10.0);

            // --- BLE framing tools -------------------------------------------------
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(right_w - 32.0);
                    ui.label(h3("BLE v3.0 V2 frames"));
                    ui.label(note(ui, "Header (8 bytes): transaction ID, 24-bit little-endian payload length, three reserved bytes, status. Frames larger than the packet limit are split with the header repeated."));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(label("PAYLOAD HEX"));
                        ui.add(egui::TextEdit::singleline(&mut app.lab_ble_payload).desired_width(220.0).font(egui::TextStyle::Monospace));
                        if secondary_button(ui, "Encode chunks").clicked() {
                            match parse_hex(&app.lab_ble_payload) {
                                Ok(payload) => match BleFrame::encode_v2(0x00, &payload, 20) {
                                    Ok(frames) => {
                                        let mut out = format!("{} payload byte(s) -> {} frame(s) at 20-byte packet limit:\n", payload.len(), frames.len());
                                        for (i, f) in frames.iter().enumerate() {
                                            out.push_str(&format!("frame {i}: {}\n", hex_compact(f)));
                                        }
                                        app.lab_result = out.trim_end().to_string();
                                    }
                                    Err(e) => app.lab_result = format!("ERROR: {e}"),
                                },
                                Err(e) => app.lab_result = format!("ERROR: {e}"),
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let legacy = BleFrame::legacy_get_firmware(0x00);
                    kv_row(ui, "Built legacy get-firmware frame (not sent)", &hex_compact(&legacy));
                    ui.label(note(ui, "Live BLE GATT transport is not opened in this build, so there is no BLE device to read or write. This panel only builds and chunks the frames you type; no example response or device value is shown."));
                });
        });
    });

    if let Some(act) = action {
        let key = app.lab_target.clone();
        run_lab_action(app, act, &key);
    }
    if raw_send {
        let key = app.lab_target.clone();
        let Some(dev) = app.device(&key).cloned() else {
            app.err("No target device selected.");
            return;
        };
        if driver::k64_pid_supported(dev.spec.pid) {
            app.lab_result = "ERROR: Kraken V4 uses 64-byte frames; the 90-byte raw builder is disabled for this target.".into();
            app.err("Raw 90-byte builder is not available for Kraken V4.");
            return;
        }
        let tx = app.lab_tx.unwrap_or_else(|| app.engine.tx_for(dev.spec.pid));
        let parse_byte = |s: &str| -> Option<u8> {
            let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
            u8::from_str_radix(t, 16).ok()
        };
        let built = (|| -> Result<RazerReport, String> {
            let class = parse_byte(&app.lab_class).ok_or_else(|| "Class must be two hex digits.".to_string())?;
            let cmd = parse_byte(&app.lab_cmd).ok_or_else(|| "Command must be two hex digits.".to_string())?;
            let args = parse_hex(&app.lab_args)?;
            RazerReport::request(tx, class, cmd, &args)
        })();
        match built {
            Ok(report) => {
                let iface = app.interface_for(&key);
                let res = app.engine.send_report("Raw report", report, iface.as_ref(), Some(&dev.spec), &app.data);
                app.lab_result = fmt_res(res);
            }
            Err(e) => {
                app.lab_result = format!("ERROR: {e}");
                app.err(e);
            }
        }
    }

    ui.add_space(12.0);

    // --- HID interfaces -----------------------------------------------------------
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(h3("HID interfaces (read-only scan)"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, &format!("{} INTERFACE(S)", app.engine.interfaces.len()), MUTED);
                    badge(ui, &format!("{} RAZER", app.engine.interfaces.iter().filter(|i| i.vendor_id == 0x1532).count()), ACCENT);
                });
            });
            ui.label(note(ui, "SetupAPI enumeration only. No device handle is opened during a scan, so audio and games are untouched."));
            ui.add_space(4.0);
            if app.engine.interfaces.is_empty() {
                ui.label(note(ui, "No HID interfaces returned. On Windows, press Rescan HID. On other platforms, detection is unavailable."));
            } else {
                egui::Grid::new("hid_iface_grid").num_columns(4).spacing([14.0, 4.0]).striped(false).show(ui, |ui| {
                    for h in ["VID", "PID", "PRODUCT", "INTERFACE PATH"] {
                        ui.label(label(h));
                    }
                    ui.end_row();
                    let mut _shown = 0;
                    for iface in &app.engine.interfaces {
                        let razer = iface.vendor_id == 0x1532;
                        if !razer && _shown >= 8 {
                            continue;
                        }
                        _shown += 1;
                        let col = if razer { ACCENT } else { MUTED };
                        ui.label(RichText::new(format!("0x{:04X}", iface.vendor_id)).size(11.0).color(col).monospace());
                        ui.label(RichText::new(format!("0x{:04X}", iface.product_id)).size(11.0).color(col).monospace());
                        let product = if iface.product.is_empty() { "-" } else { iface.product.as_str() };
                        ui.add(egui::Label::new(RichText::new(product).size(11.5).color(if razer { TEXT } else { TEXT_DIM })).truncate()).on_hover_text(product);
                        ui.add(egui::Label::new(RichText::new(&iface.device_path).size(10.5).color(MUTED).monospace()).truncate()).on_hover_text(iface.device_path.as_str());
                        ui.end_row();
                    }
                });
                let razer_n = app.engine.interfaces.iter().filter(|i| i.vendor_id == 0x1532).count();
                let non_razer_n = app.engine.interfaces.len() - razer_n;
                if non_razer_n > 8 {
                    ui.label(note(ui, &format!("{} non-Razer interface(s) omitted from the table; 8 shown.", non_razer_n - 8)));
                }
            }
        });

    ui.add_space(12.0);

    // --- Log console ----------------------------------------------------------------
    Frame::new()
        .fill(Color32::from_rgb(10, 15, 24))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(h3("Report log"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ghost_button(ui, "Clear log").clicked() {
                        app.engine.clear_logs();
                    }
                    let mut show = app.lab_show_hex;
                    if toggle_chip(ui, &mut show, "HEX PAYLOADS ON", "HEX PAYLOADS OFF") {
                        app.lab_show_hex = show;
                    }
                    badge(ui, &format!("{} ENTRIES", app.engine.logs.len()), MUTED);
                });
            });
            ui.add_space(2.0);
            ScrollArea::vertical().id_salt("lab_log_scroll").max_height(270.0).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if app.engine.logs.is_empty() {
                    ui.label(note(ui, "No reports yet. Run a quick command or send a raw report."));
                }
                for entry in &app.engine.logs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&entry.elapsed).size(10.5).color(MUTED).monospace());
                        ui.label(RichText::new(entry.level.tag()).size(10.5).strong().color(rgb_color(entry.level.color())).monospace());
                        ui.add(egui::Label::new(RichText::new(&entry.text).size(11.5).color(TEXT_DIM).monospace()).wrap());
                    });
                    if app.lab_show_hex {
                        if let Some(hex) = &entry.hex {
                            Frame::new()
                                .fill(Color32::from_rgb(7, 11, 18))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.add(egui::Label::new(RichText::new(hex.trim_end()).size(10.5).color(MUTED).monospace()).selectable(true));
                                });
                        }
                    }
                }
            });
        });

}
