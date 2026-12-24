//! Macros: library, editor, timeline playback preview and key recorder.

use eframe::egui::{self, Align2, Color32, ComboBox, CornerRadius, DragValue, FontId, Frame, Margin, Rect, RichText, Sense, Stroke};

use super::theme::*;
use crate::core::Rgb;
use super::widgets::*;
use super::SynapsisApp;
use crate::core::macro_engine::{format_ms, MacroButton, MacroDef, MacroEvent, MacroEventKind, MacroTrigger, RepeatMode};
use crate::driver::LogLevel;

const COLORS: [Rgb; 6] = [
    [68, 240, 138],
    [45, 212, 239],
    [162, 104, 255],
    [255, 86, 196],
    [255, 184, 77],
    [255, 92, 108],
];

const KIND_LABELS: [&str; 10] = [
    "Key tap",
    "Key down",
    "Key up",
    "Mouse click",
    "Mouse down",
    "Mouse up",
    "Mouse move",
    "Scroll wheel",
    "Delay",
    "Type text",
];

fn kind_index(kind: &MacroEventKind) -> usize {
    match kind {
        MacroEventKind::KeyTap(_) => 0,
        MacroEventKind::KeyDown(_) => 1,
        MacroEventKind::KeyUp(_) => 2,
        MacroEventKind::MouseClick(_) => 3,
        MacroEventKind::MouseDown(_) => 4,
        MacroEventKind::MouseUp(_) => 5,
        MacroEventKind::MouseMove(_, _) => 6,
        MacroEventKind::Scroll(_) => 7,
        MacroEventKind::Delay => 8,
        MacroEventKind::Text(_) => 9,
    }
}

fn default_kind(idx: usize) -> MacroEventKind {
    match idx {
        0 => MacroEventKind::KeyTap("A".into()),
        1 => MacroEventKind::KeyDown("A".into()),
        2 => MacroEventKind::KeyUp("A".into()),
        3 => MacroEventKind::MouseClick(MacroButton::Left),
        4 => MacroEventKind::MouseDown(MacroButton::Left),
        5 => MacroEventKind::MouseUp(MacroButton::Left),
        6 => MacroEventKind::MouseMove(0, 0),
        7 => MacroEventKind::Scroll(1),
        8 => MacroEventKind::Delay,
        _ => MacroEventKind::Text(String::new()),
    }
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let mut create_new = false;
    page_header(
        ui,
        "Macros",
        "Macros",
        "Build keystroke, mouse and text sequences. Bind a macro to a real trigger key or mouse button; Play once, Repeat N times, Hold to repeat and Toggle all run real input through Windows SendInput.",
        |ui| {
            if primary_button(ui, "+ New macro").clicked() {
                create_new = true;
            }
        },
    );
    if create_new {
        let id = app.data.insert_macro("New Macro");
        app.macros_selected = Some(id);
        app.macro_play_started = None;
        app.dirty();
        app.info("Macro created. Add events or start key recording.");
    }

    banner(
        ui,
        cyan(),
        "Macros run from a real trigger key or mouse button.",
        "Set a Trigger on a macro: a key combination (Ctrl, Alt and/or Shift plus one letter A-Z or digit 0-9) or a mouse button. Synapsis polls it every 50 ms while the app runs, including in the background. Play once and Repeat N times start one run; Hold to repeat loops while the trigger is held and stops when it is released; Toggle starts on the first press and stops on the next. Trigger input and Play live send real keyboard and mouse input to Windows, and both are always refused while a game, linked game, known Call of Duty process or fullscreen foreground app runs. Do not put the trigger key inside the same macro: its own output can press the trigger again.",
    );
    ui.add_space(10.0);

    if app.data.macros.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            empty_state(ui, "No macros yet", "Create a macro, then add key taps, delays, mouse actions or text steps.");
        });
        return;
    }

    if app.macros_selected.as_ref().map(|id| !app.data.macros.iter().any(|m| &m.id == id)).unwrap_or(true) {
        app.macros_selected = app.data.macros.first().map(|m| m.id.clone());
        app.macro_play_started = None;
    }
    let sel_id = app.macros_selected.clone().unwrap_or_default();
    let sel_idx = app.data.macros.iter().position(|m| m.id == sel_id).unwrap_or(0);

    let total_w = ui.available_width();
    let left_w = (total_w * 0.27).clamp(240.0, 330.0);
    let right_w = (total_w - left_w - 14.0).max(460.0);

    let mut m: MacroDef = app.data.macros[sel_idx].clone();
    let mut changed = false;
    let mut delete_macro = false;
    let mut live_clicked = false;
    let mut stop_live = false;
    let mut preview_restart = false;
    let mut preview_stop = false;
    let mut record_toggle = false;
    let mut name_editing = false;
    let trigger_problem: Option<String> = match &m.trigger {
        MacroTrigger::None if m.repeat.needs_trigger() => {
            Some("Hold to repeat and Toggle need a trigger key or mouse button. Set a Trigger, or choose Play once / Repeat N times.".into())
        }
        MacroTrigger::Key { .. } if !m.trigger.key_valid() => {
            Some("Trigger key needs at least one of Ctrl, Alt or Shift and one letter A-Z or digit 0-9.".into())
        }
        _ => None,
    };
    let invalid_step: Option<(usize, String)> = m.events.iter().enumerate().find_map(|(i, ev)| match &ev.kind {
        MacroEventKind::KeyTap(k) | MacroEventKind::KeyDown(k) | MacroEventKind::KeyUp(k) => {
            if crate::core::macro_engine::parse_keystroke(k).is_none() {
                Some((i, k.clone()))
            } else {
                None
            }
        }
        _ => None,
    });

    ui.horizontal_top(|ui| {
        // --- Macro library -----------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(left_w);
            let macros = app.data.macros.clone();
            let mut select: Option<String> = None;
            for def in &macros {
                let selected = def.id == sel_id;
                let (resp, _) = selectable_card(ui, selected, ("macro-card", &def.id), |ui| {
                    ui.set_width(left_w - 30.0);
                    ui.horizontal(|ui| {
                        let (sw, _) = ui.allocate_exact_size(egui::vec2(6.0, 38.0), Sense::hover());
                        ui.painter().rect_filled(sw, CornerRadius::same(3), rgb_color(def.color));
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(RichText::new(&def.name).size(13.5).strong().color(ink())).truncate());
                            ui.label(RichText::new(def.summary()).size(11.0).color(muted_fg()));
                            ui.label(RichText::new(def.repeat.label()).size(10.5).color(muted_fg()));
                        });
                    });
                });
                if resp.clicked() && !selected {
                    select = Some(def.id.clone());
                }
                ui.add_space(4.0);
            }
            if let Some(id) = select {
                if app.macro_recording {
                    app.macro_recording = false;
                }
                app.macros_selected = Some(id);
                app.macro_play_started = None;
            }
        });

        ui.add_space(14.0);

        // --- Editor -------------------------------------------------------------
        ui.vertical(|ui| {
            ui.set_width(right_w);

            // Header card: name, description, repeat, colours
            card_frame()
                .show(ui, |ui| {
                    ui.set_width(right_w - 40.0);
                    ui.horizontal(|ui| {
                        card_heading(ui, "Macro editor");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} · {}", m.summary(), m.repeat.label())).size(11.5).color(muted_fg()));
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(label("NAME"));
                    let name_resp = ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(f32::INFINITY));
                    if name_resp.changed() {
                        changed = true;
                    }
                    // An empty name is kept only while the name field has focus; it is replaced
                    // with "Unnamed Macro" when focus leaves, not on every keystroke.
                    name_editing = name_resp.has_focus();
                    ui.label(label("DESCRIPTION"));
                    if ui.add(egui::TextEdit::singleline(&mut m.description).hint_text("What does this macro do?").desired_width(f32::INFINITY)).changed() {
                        changed = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Colour").size(12.0).color(muted_fg()));
                        for c in COLORS {
                            let selected = m.color == c;
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
                            ui.painter().rect_filled(rect, CornerRadius::same(soft_radius()), rgb_color(c));
                            if selected {
                                ui.painter().rect_stroke(rect.expand(1.5), CornerRadius::same(7), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Outside);
                            }
                            if resp.clicked() {
                                m.color = c;
                                changed = true;
                            }
                        }
                        if ui.color_edit_button_srgb(&mut m.color).changed() {
                            changed = true;
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Repeat mode").size(12.0).color(muted_fg()));
                        let old_mode = m.repeat;
                        let mut mode = old_mode;
                        ComboBox::from_id_salt("macro_repeat_mode").selected_text(mode.label()).width(170.0).show_ui(ui, |ui| {
                            for rm in RepeatMode::all() {
                                ui.selectable_value(&mut mode, rm, rm.label());
                            }
                        });
                        if mode != old_mode {
                            m.repeat = mode;
                            changed = true;
                        }
                        if m.repeat == RepeatMode::RepeatCount {
                            ui.label(RichText::new("Times").size(12.0).color(muted_fg()));
                            if ui.add(DragValue::new(&mut m.repeat_count).range(1..=99)).changed() {
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Trigger").size(12.0).color(muted_fg())).on_hover_text("Polled with GetAsyncKeyState every 50 ms while Synapsis runs, including in the background.");
                        let old_kind = match &m.trigger { MacroTrigger::None => 0usize, MacroTrigger::Key { .. } => 1, MacroTrigger::Mouse { .. } => 2 };
                        let mut kind = old_kind;
                        ComboBox::from_id_salt("macro_trigger_kind").selected_text(["None", "Key combo", "Mouse button"][old_kind]).width(130.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut kind, 0, "None");
                            ui.selectable_value(&mut kind, 1, "Key combo");
                            ui.selectable_value(&mut kind, 2, "Mouse button");
                        });
                        if kind != old_kind {
                            m.trigger = match kind {
                                0 => MacroTrigger::None,
                                1 => MacroTrigger::Key { ctrl: true, alt: false, shift: false, key: "J".into() },
                                _ => MacroTrigger::Mouse { button: MacroButton::Left },
                            };
                            changed = true;
                        }
                        match &mut m.trigger {
                            MacroTrigger::None => {
                                ui.label(note(ui, "No trigger: use the Play live button."));
                            }
                            MacroTrigger::Key { ctrl, alt, shift, key } => {
                                if ui.checkbox(ctrl, "Ctrl").changed() { changed = true; }
                                if ui.checkbox(alt, "Alt").changed() { changed = true; }
                                if ui.checkbox(shift, "Shift").changed() { changed = true; }
                                let mut text = key.clone();
                                if ui.add(egui::TextEdit::singleline(&mut text).hint_text("A-Z / 0-9").desired_width(46.0).char_limit(1)).changed() {
                                    *key = text.chars().find(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_default();
                                    changed = true;
                                }
                            }
                            MacroTrigger::Mouse { button } => {
                                let old_b = *button;
                                let mut b = old_b;
                                ComboBox::from_id_salt("macro_trigger_mouse").selected_text(old_b.label()).width(130.0).show_ui(ui, |ui| {
                                    for opt in MacroButton::all() {
                                        ui.selectable_value(&mut b, opt, opt.label());
                                    }
                                });
                                if b != old_b {
                                    *button = b;
                                    changed = true;
                                }
                            }
                        }
                    });
                    if let Some(problem) = &trigger_problem {
                        ui.add_space(2.0);
                        ui.label(RichText::new(problem.as_str()).size(11.5).strong().color(amber()));
                    }
                });

            ui.add_space(10.0);

            // Playback / recording card
            let total_ms = m.duration_ms().max(1);
            let elapsed = app.macro_play_started.map(|t| t.elapsed().as_millis() as u32).unwrap_or(0);
            let looped = elapsed % total_ms;
            let active = if app.macro_play_started.is_some() { m.active_event(looped) } else { None };

            card_frame()
                .show(ui, |ui| {
                    ui.set_width(right_w - 40.0);
                    ui.horizontal(|ui| {
                        card_heading(ui, "Timeline preview");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} / {}", format_ms(looped), format_ms(total_ms))).size(11.5).color(muted_fg()).monospace());
                        });
                    });
                    ui.add_space(2.0);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, CornerRadius::same(soft_radius()), input_bg());
                    painter.rect_stroke(rect, CornerRadius::same(soft_radius()), Stroke::new(1.0_f32, border_soft()), egui::StrokeKind::Inside);
                    let inner = rect.shrink2(egui::vec2(8.0, 10.0));
                    if m.events.is_empty() {
                        painter.text(inner.center(), Align2::CENTER_CENTER, "No events yet", FontId::proportional(12.0), muted_fg());
                    } else {
                        let scale = inner.width() / total_ms as f32;
                        let mut x = inner.left();
                        for (i, ev) in m.events.iter().enumerate() {
                            let w = (ev.delay_ms as f32 * scale).max(3.0);
                            let seg = Rect::from_min_size(egui::pos2(x, inner.top()), egui::vec2((w - 1.0).max(2.0), inner.height()));
                            let base = rgb_color(m.color);
                            let col = if active == Some(i) { accent() } else { alpha(base, 130) };
                            painter.rect_filled(seg, CornerRadius::same(3), col);
                            if w > 26.0 {
                                painter.text(seg.left_top() + egui::vec2(4.0, 3.0), Align2::LEFT_TOP, ev.kind.short_kind(), FontId::monospace(8.0), if active == Some(i) { on_accent() } else { on_accent() });
                            }
                            x += w;
                        }
                        if app.macro_play_started.is_some() {
                            let px = inner.left() + inner.width() * (looped as f32 / total_ms as f32);
                            painter.line_segment([egui::pos2(px, rect.top() + 4.0), egui::pos2(px, rect.bottom() - 4.0)], Stroke::new(2.0_f32, accent()));
                        }
                    }
                    ui.add_space(6.0);
                    let game_running = app.engine.game_running().map(|s| s.to_string());
                    let live_block_reason: Option<String> = if m.events.is_empty() {
                        Some("Add at least one event to play live.".into())
                    } else if let Some((i, k)) = &invalid_step {
                        Some(format!("Step {} has an invalid key '{}'. Use A, Enter, ArrowUp, F4 or a chord like Ctrl+C.", i + 1, k.trim()))
                    } else if let Some(problem) = &trigger_problem {
                        Some(problem.clone())
                    } else if let Some(game) = &game_running {
                        Some(format!("Play live is blocked while {game} runs. Nothing is sent."))
                    } else {
                        None
                    };
                    ui.horizontal_wrapped(|ui| {
                        if primary_button_with(ui, if app.macro_play_started.is_some() { "Restart preview" } else { "Preview playback" }, !m.events.is_empty(), "Add at least one event to preview playback.").clicked() {
                            preview_restart = true;
                        }
                        if app.macro_play_started.is_some() && secondary_button(ui, "Stop preview").clicked() {
                            preview_stop = true;
                        }
                        let live_resp = secondary_button_with(ui, "Play live", live_block_reason.is_none(), live_block_reason.as_deref().unwrap_or(""));
                        let live_resp = if live_block_reason.is_none() {
                            live_resp.on_hover_text("Sends real keyboard and mouse input to Windows. Always refused while a game, linked game, known Call of Duty process or fullscreen foreground app runs; nothing is sent then. Hold to repeat and Toggle loop until Stop live macro is pressed or their trigger ends.")
                        } else {
                            live_resp
                        };
                        if live_resp.clicked() {
                            live_clicked = true;
                        }
                        if app.engine.macro_running() && danger_button(ui, "Stop live macro").clicked() {
                            stop_live = true;
                        }
                        let rec_label = if app.macro_recording { "Stop recording" } else { "Record keys in this window" };
                        let rec_fill = if app.macro_recording { danger_fill() } else { surface_2() };
                        let rec_stroke = if app.macro_recording { Stroke::new(1.0_f32, red()) } else { Stroke::new(1.0_f32, border()) };
                        if ui.add(egui::Button::new(RichText::new(rec_label).size(12.5).strong().color(if app.macro_recording { red() } else { ink() })).fill(rec_fill).stroke(rec_stroke).corner_radius(8).min_size(egui::vec2(0.0, 32.0))).clicked() {
                            record_toggle = true;
                        }
                    });
                    if app.macro_recording {
                        ui.add_space(4.0);
                        banner(ui, amber(), "Recording to the open macro.", "Press keys outside text fields. Each key becomes a key-tap step. Recording captures keys typed in this window only; it does not record the global trigger. Stop recording before editing text fields.");
                    }
                    if m.events.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Preview playback and Play live are disabled: add at least one event first.").size(11.5).strong().color(amber()));
                    }
                    if let Some((i, k)) = &invalid_step {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("Step {} has an invalid key '{}'. It would stop live playback, so Play live is disabled. Use a key name such as A, Enter, ArrowUp, F4 or a chord such as Ctrl+C.", i + 1, k.trim())).size(11.5).strong().color(amber()));
                    }
                    if let Some(game) = &game_running {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("Play live is blocked now: {game} is running. A live macro cannot start and nothing is sent while a game, linked game, known Call of Duty process or fullscreen foreground app runs.")).size(11.5).strong().color(amber()));
                    }
                    ui.add_space(2.0);
                    ui.label(note(ui, "Preview playback animates only inside Synapsis. Live playback and triggers use Windows SendInput and send real input to the focused window. Play live and triggers are always refused while a game, linked game, known Call of Duty process or fullscreen foreground app runs, whether Pause writes in games is ON or OFF; a running live macro stops and releases held keys when a game starts or on Stop live macro. Play once runs one pass; Repeat N times runs the set number; Hold to repeat loops while the trigger is held and stops on release; Toggle loops until the trigger is pressed again or Stop live macro is pressed."));
                });

            ui.add_space(10.0);

            // Events list
            card_frame()
                .show(ui, |ui| {
                    ui.set_width(right_w - 40.0);
                    ui.horizontal(|ui| {
                        card_heading(ui, "Events");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, "Delete macro").clicked() {
                                delete_macro = true;
                            }
                        });
                    });
                    ui.add_space(2.0);

                    let mut move_ev: Option<(usize, isize)> = None;
                    let mut del_ev: Option<usize> = None;
                    if m.events.is_empty() {
                        empty_state(ui, "Empty sequence", "Add an event below or use Record keys in this window.");
                    }
                    let events_len = m.events.len();
                    for (i, ev) in m.events.iter_mut().enumerate() {
                        Frame::new()
                            .fill(input_bg())
                            .stroke(Stroke::new(1.0_f32, if active == Some(i) { accent() } else { border_soft() }))
                            .corner_radius(CornerRadius::same(soft_radius()))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_width(right_w - 60.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:02}", i + 1)).size(11.0).color(muted_fg()).monospace());
                                    let mut delay = ev.delay_ms;
                                    if ui.add(DragValue::new(&mut delay).range(0..=600_000).speed(5).suffix(" ms")).on_hover_text("Delay before this event").changed() {
                                        ev.delay_ms = delay;
                                        changed = true;
                                    }
                                    let old_idx = kind_index(&ev.kind);
                                    let mut kind_idx = old_idx;
                                    ComboBox::from_id_salt(("ev_kind", i)).selected_text(KIND_LABELS[old_idx]).width(104.0).show_ui(ui, |ui| {
                                        for (k, label) in KIND_LABELS.iter().enumerate() {
                                            ui.selectable_value(&mut kind_idx, k, *label);
                                        }
                                    });
                                    if kind_idx != old_idx {
                                        ev.kind = default_kind(kind_idx);
                                        changed = true;
                                    }
                                    match &mut ev.kind {
                                        MacroEventKind::KeyTap(k) | MacroEventKind::KeyDown(k) | MacroEventKind::KeyUp(k) => {
                                            if ui.add(egui::TextEdit::singleline(k).hint_text("A, Enter, Ctrl+C").desired_width(130.0)).changed() {
                                                changed = true;
                                            }
                                        }
                                        MacroEventKind::MouseClick(b) | MacroEventKind::MouseDown(b) | MacroEventKind::MouseUp(b) => {
                                            let old = *b;
                                            let mut new_b = old;
                                            ComboBox::from_id_salt(("ev_btn", i)).selected_text(old.label()).width(128.0).show_ui(ui, |ui| {
                                                for opt in MacroButton::all() {
                                                    ui.selectable_value(&mut new_b, opt, opt.label());
                                                }
                                            });
                                            if new_b != old {
                                                *b = new_b;
                                                changed = true;
                                            }
                                        }
                                        MacroEventKind::MouseMove(dx, dy) => {
                                            ui.label(RichText::new("dx").size(11.0).color(muted_fg()));
                                            if ui.add(DragValue::new(dx).range(-4000..=4000).prefix("x ")).changed() {
                                                changed = true;
                                            }
                                            ui.label(RichText::new("dy").size(11.0).color(muted_fg()));
                                            if ui.add(DragValue::new(dy).range(-4000..=4000).prefix("y ")).changed() {
                                                changed = true;
                                            }
                                        }
                                        MacroEventKind::Scroll(n) => {
                                            ui.label(RichText::new("notches").size(11.0).color(muted_fg()));
                                            if ui.add(DragValue::new(n).range(-20..=20)).changed() {
                                                changed = true;
                                            }
                                        }
                                        MacroEventKind::Text(t) => {
                                            if ui.add(egui::TextEdit::singleline(t).hint_text("Text to type").desired_width(300.0)).changed() {
                                                changed = true;
                                            }
                                        }
                                        MacroEventKind::Delay => {
                                            ui.label(note(ui, "Pause for the delay time."));
                                        }
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::Button::new(RichText::new("x").size(14.0).color(text_dim())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Delete step").clicked() {
                                            del_ev = Some(i);
                                        }
                                        if i + 1 < events_len && ui.add(egui::Button::new(RichText::new("Dn").size(12.0).color(text_dim())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Move down").clicked() {
                                            move_ev = Some((i, 1));
                                        }
                                        if i > 0 && ui.add(egui::Button::new(RichText::new("Up").size(12.0).color(text_dim())).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Move up").clicked() {
                                            move_ev = Some((i, -1));
                                        }
                                    });
                                });
                            });
                        ui.add_space(3.0);
                    }
                    if let Some((i, dir)) = move_ev {
                        let j = (i as isize + dir).clamp(0, m.events.len() as isize - 1) as usize;
                        if i != j {
                            m.events.swap(i, j);
                            changed = true;
                        }
                    }
                    if let Some(i) = del_ev {
                        if i < m.events.len() {
                            m.events.remove(i);
                            changed = true;
                        }
                    }

                    divider(ui);
                    ui.label(h3("Add an event"));
                    ui.horizontal_wrapped(|ui| {
                        let mut nk = app.macro_new_kind.min(KIND_LABELS.len() - 1);
                        ComboBox::from_id_salt("macro_new_kind").selected_text(KIND_LABELS[nk]).width(120.0).show_ui(ui, |ui| {
                            for (k, label) in KIND_LABELS.iter().enumerate() {
                                ui.selectable_value(&mut nk, k, *label);
                            }
                        });
                        app.macro_new_kind = nk;
                        match nk {
                            0 | 1 | 2 => {
                                ui.add(egui::TextEdit::singleline(&mut app.macro_new_key).hint_text("A, Enter, Ctrl+C").desired_width(120.0));
                            }
                            3 | 4 | 5 => {
                                let old = app.macro_new_button.min(4);
                                app.macro_new_button = old;
                                ComboBox::from_id_salt("macro_new_btn").selected_text(MacroButton::all()[old].label()).width(130.0).show_ui(ui, |ui| {
                                    for (i, b) in MacroButton::all().into_iter().enumerate() {
                                        ui.selectable_value(&mut app.macro_new_button, i, b.label());
                                    }
                                });
                            }
                            6 => {
                                ui.label(RichText::new("dx").size(11.0).color(muted_fg()));
                                ui.add(DragValue::new(&mut app.macro_new_x).range(-4000..=4000));
                                ui.label(RichText::new("dy").size(11.0).color(muted_fg()));
                                ui.add(DragValue::new(&mut app.macro_new_y).range(-4000..=4000));
                            }
                            7 => {
                                ui.label(RichText::new("notches").size(11.0).color(muted_fg()));
                                ui.add(DragValue::new(&mut app.macro_new_x).range(-20..=20));
                            }
                            9 => {
                                ui.add(egui::TextEdit::singleline(&mut app.macro_new_text).hint_text("Text to type").desired_width(220.0));
                            }
                            _ => {}
                        }
                        ui.label(RichText::new("delay").size(11.0).color(muted_fg()));
                        ui.add(DragValue::new(&mut app.macro_new_delay).range(0..=600_000).speed(5).suffix(" ms"));
                        if secondary_button(ui, "+ Add step").clicked() {
                            if matches!(nk, 0 | 1 | 2) && crate::core::macro_engine::parse_keystroke(&app.macro_new_key).is_none() {
                                app.err(format!(
                                    "Step not added: '{}' is not a valid key or chord. Use a key name such as A, Enter, ArrowUp, F4 or a chord such as Ctrl+C.",
                                    app.macro_new_key.trim()
                                ));
                            } else {
                                let kind = match nk {
                                    0 => MacroEventKind::KeyTap(app.macro_new_key.clone()),
                                    1 => MacroEventKind::KeyDown(app.macro_new_key.clone()),
                                    2 => MacroEventKind::KeyUp(app.macro_new_key.clone()),
                                    3 => MacroEventKind::MouseClick(MacroButton::all()[app.macro_new_button.min(4)]),
                                    4 => MacroEventKind::MouseDown(MacroButton::all()[app.macro_new_button.min(4)]),
                                    5 => MacroEventKind::MouseUp(MacroButton::all()[app.macro_new_button.min(4)]),
                                    6 => MacroEventKind::MouseMove(app.macro_new_x, app.macro_new_y),
                                    7 => MacroEventKind::Scroll(app.macro_new_x),
                                    8 => MacroEventKind::Delay,
                                    _ => MacroEventKind::Text(app.macro_new_text.clone()),
                                };
                                m.events.push(MacroEvent::new(app.macro_new_delay, kind));
                                changed = true;
                                app.info(format!("Added step: {}", KIND_LABELS[nk]));
                            }
                        }
                    });
                });
        });
    });

    // Commit editor changes before side effects that read stored macros.
    if changed {
        if !name_editing && m.name.trim().is_empty() {
            m.name = "Unnamed Macro".into();
        }
        if let Some(slot) = app.data.macros.iter_mut().find(|x| x.id == sel_id) {
            *slot = m.clone();
        }
        app.dirty();
    }

    // Restart preview restarts the animation; Stop preview stops it. They are separate actions.
    if preview_stop {
        app.macro_play_started = None;
    }
    if preview_restart {
        app.macro_play_started = Some(std::time::Instant::now());
    }
    if record_toggle {
        app.macro_recording = !app.macro_recording;
        app.macro_record_last = std::time::Instant::now();
        if app.macro_recording {
            app.macro_play_started = None;
            app.info("Key recording started for this macro. Keys typed in this window are captured.");
        } else {
            app.info("Key recording stopped.");
        }
    }
    if stop_live {
        app.engine.cancel_macro();
        app.macro_trigger_owner = None;
        app.info("Live macro stop requested. Held keys and buttons are released.");
    }
    if live_clicked {
        // Use the freshly committed macro from storage.
        if let Some(current) = app.data.macros.iter().find(|x| x.id == sel_id).cloned() {
            match app.engine.play_macro_live(&current, &app.data) {
                Ok(()) => app.ok("Live macro playback started on a worker thread."),
                Err(err) => app.err(err),
            }
        }
    }
    if delete_macro {
        app.data.macros.retain(|x| x.id != sel_id);
        app.macros_selected = app.data.macros.first().map(|x| x.id.clone());
        app.macro_play_started = None;
        app.macro_recording = false;
        app.dirty();
        app.info("Macro deleted.");
    }
}

#[cfg(windows)]
fn vk_down(vk: i32) -> bool {
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(target_os = "linux")]
fn vk_down(vk: i32) -> bool {
    crate::driver::platform::key_down(vk)
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn vk_down(_vk: i32) -> bool {
    false
}

/// True while the macro's real trigger key combination or mouse button is held. Modifiers
/// must match exactly, so a no-modifier trigger does not fire while Ctrl, Alt or Shift is held.
fn trigger_held(trigger: &MacroTrigger) -> bool {
    match trigger {
        MacroTrigger::None => false,
        MacroTrigger::Key { ctrl, alt, shift, key } => {
            if !trigger.key_valid() {
                return false;
            }
            if *ctrl != vk_down(0x11) || *alt != vk_down(0x12) || *shift != vk_down(0x10) {
                return false;
            }
            let Some(ch) = key.chars().next() else { return false };
            vk_down(ch.to_ascii_uppercase() as i32)
        }
        MacroTrigger::Mouse { button } => {
            let vk = match button {
                MacroButton::Left => 0x01,
                MacroButton::Right => 0x02,
                MacroButton::Middle => 0x04,
                MacroButton::Back => 0x05,
                MacroButton::Forward => 0x06,
            };
            vk_down(vk)
        }
    }
}

/// Poll every macro trigger every 50 ms and work the real modes: fixed triggers start one run,
/// Hold to repeat starts while held and stops on release, Toggle starts and stops on presses.
/// The live-macro worker re-checks the game guard before every event; presses while a game
/// runs are refused by `play_macro_live` and nothing is sent.
pub fn tick_macro_triggers(app: &mut SynapsisApp, _ctx: &egui::Context, now: std::time::Instant) {
    if now.duration_since(app.last_macro_trigger_poll) < std::time::Duration::from_millis(50) {
        return;
    }
    app.last_macro_trigger_poll = now;
    let macros = app.data.macros.clone();
    if !app.engine.macro_running() {
        if let Some(owner) = app.macro_trigger_owner.take() {
            if let Some(m) = macros.iter().find(|m| m.id == owner) {
                app.engine.log(LogLevel::Info, format!("Macro '{}' trigger run ended; trigger ownership cleared.", m.name));
            }
        }
    }
    let mut next_down: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    for m in &macros {
        let held = trigger_held(&m.trigger);
        let was = app.macro_trigger_down.get(&m.id).copied().unwrap_or(false);
        next_down.insert(m.id.clone(), held);
        if !m.trigger.is_bound() || !m.trigger.key_valid() {
            continue;
        }
        let pressed = held && !was;
        let released = !held && was;
        if !pressed && !released {
            continue;
        }
        let owner_here = app.macro_trigger_owner.as_deref() == Some(m.id.as_str());
        match m.repeat {
            RepeatMode::HoldToRepeat => {
                if pressed && !app.engine.macro_running() {
                    if m.events.is_empty() {
                        app.engine.log(LogLevel::Warn, format!("Macro '{}' trigger {} ignored: the macro has no events.", m.name, m.trigger.label()));
                    } else {
                        match app.engine.play_macro_live(m, &app.data) {
                            Ok(()) => {
                                app.macro_trigger_owner = Some(m.id.clone());
                                app.engine.log(LogLevel::Info, format!("Macro '{}' started by trigger {} (hold to repeat).", m.name, m.trigger.label()));
                            }
                            Err(e) => app.err(format!("Macro '{}' trigger {}: {e}", m.name, m.trigger.label())),
                        }
                    }
                } else if released && app.engine.macro_running() && owner_here {
                    app.engine.cancel_macro();
                    app.macro_trigger_owner = None;
                    app.engine.log(LogLevel::Info, format!("Macro '{}' trigger {} released; hold run stopped.", m.name, m.trigger.label()));
                }
            }
            RepeatMode::Toggle => {
                if pressed {
                    if app.engine.macro_running() {
                        if owner_here {
                            app.engine.cancel_macro();
                            app.macro_trigger_owner = None;
                            app.engine.log(LogLevel::Info, format!("Macro '{}' toggled off by trigger {}.", m.name, m.trigger.label()));
                        }
                    } else if m.events.is_empty() {
                        app.engine.log(LogLevel::Warn, format!("Macro '{}' trigger {} ignored: the macro has no events.", m.name, m.trigger.label()));
                    } else {
                        match app.engine.play_macro_live(m, &app.data) {
                            Ok(()) => {
                                app.macro_trigger_owner = Some(m.id.clone());
                                app.engine.log(LogLevel::Info, format!("Macro '{}' toggled on by trigger {}.", m.name, m.trigger.label()));
                            }
                            Err(e) => app.err(format!("Macro '{}' trigger {}: {e}", m.name, m.trigger.label())),
                        }
                    }
                }
            }
            RepeatMode::PlayOnce | RepeatMode::RepeatCount => {
                if pressed && !app.engine.macro_running() {
                    if m.events.is_empty() {
                        app.engine.log(LogLevel::Warn, format!("Macro '{}' trigger {} ignored: the macro has no events.", m.name, m.trigger.label()));
                    } else {
                        match app.engine.play_macro_live(m, &app.data) {
                            Ok(()) => {
                                app.macro_trigger_owner = Some(m.id.clone());
                                app.engine.log(LogLevel::Info, format!("Macro '{}' started by trigger {} ({}).", m.name, m.trigger.label(), m.repeat.label()));
                            }
                            Err(e) => app.err(format!("Macro '{}' trigger {}: {e}", m.name, m.trigger.label())),
                        }
                    }
                }
            }
        }
    }
    if !app.engine.macro_running() {
        app.macro_trigger_owner = None;
    }
    app.macro_trigger_down = next_down;
}
