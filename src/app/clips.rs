//! Round 16: the CLIPS page (game clipping / Cortex clips).
//!
//! Shows the replay buffer state, the active game, capture settings, and the
//! saved clips with a real thumbnail, length, size, play, open folder, rename
//! and delete. Every value comes from real files and real captures.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, TextureHandle, TextureOptions};

use crate::clipper::{self, ClipInfo};
use crate::core::state::ClipSettings;
use crate::driver::LogLevel;

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;

pub struct ClipsUi {
    pub clips: Vec<ClipInfo>,
    pub thumbs: HashMap<PathBuf, TextureHandle>,
    pub thumbs_tried: HashMap<PathBuf, Instant>,
    pub refresh_at: Instant,
    pub renaming: Option<(PathBuf, String)>,
    pub storage_used: u64,
    pub storage_files: usize,
}

impl Default for ClipsUi {
    fn default() -> Self {
        Self {
            clips: Vec::new(),
            thumbs: HashMap::new(),
            thumbs_tried: HashMap::new(),
            refresh_at: Instant::now() - Duration::from_secs(5),
            renaming: None,
            storage_used: 0,
            storage_files: 0,
        }
    }
}

fn human_size(bytes: u64) -> String {
    let mb = bytes as f32 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{:.1} MB", mb)
    }
}

fn fmt_len(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn refresh_clips(app: &mut SynapsisApp) {
    let cfg = app.data.settings.clips.clone();
    let ff = app.ffmpeg_path();
    let clips = clipper::list_clips(&cfg, ff.as_deref());
    let used: u64 = clips.iter().map(|c| c.size_bytes).sum();
    app.clips_ui.storage_used = used;
    app.clips_ui.storage_files = clips.len();
    // Drop stale thumbnails for deleted clips.
    let paths: Vec<PathBuf> = clips.iter().map(|c| c.path.clone()).collect();
    app.clips_ui.thumbs.retain(|p, _| paths.contains(p));
    app.clips_ui.clips = clips;
}

fn load_thumbnail(ctx: &egui::Context, app: &mut SynapsisApp, path: &Path, ffmpeg: &Path) {
    if app.clips_ui.thumbs.contains_key(path) {
        return;
    }
    if let Some(t) = app.clips_ui.thumbs_tried.get(path) {
        if t.elapsed() < Duration::from_secs(10) {
            return;
        }
    }
    app.clips_ui.thumbs_tried.insert(path.to_path_buf(), Instant::now());
    const W: usize = 192;
    const H: usize = 108;
    let out = crate::win_proc::hidden(Command::new(ffmpeg))
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &format!("scale={W}:{H}"), "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .output();
    if let Ok(o) = out {
        if o.status.success() && o.stdout.len() >= W * H * 3 {
            let img = egui::ColorImage::from_rgb([W, H], &o.stdout[..W * H * 3]);
            let name = format!("clip-thumb-{}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            let handle = ctx.load_texture(name, img, TextureOptions::LINEAR);
            app.clips_ui.thumbs.insert(path.to_path_buf(), handle);
        }
    }
}

fn open_path(path: &Path, reveal: bool) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer.exe");
        if reveal {
            cmd.arg("/select,").arg(path);
        } else {
            cmd.arg(path);
        }
        let _ = crate::win_proc::hidden(cmd).spawn();
    }
    #[cfg(not(windows))]
    {
        // Linux: xdg-open plays the clip (or opens the file's folder for a reveal request).
        let target: &Path = if reveal { path.parent().unwrap_or(path) } else { path };
        let _ = crate::clipper::open_in_system(target);
    }
}

fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer.exe");
        cmd.arg(dir);
        let _ = crate::win_proc::hidden(cmd).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = crate::clipper::open_in_system(dir);
    }
}

fn rename_clip(old: &Path, new_name: &str) -> Result<PathBuf, String> {
    let mut n = new_name.trim().to_string();
    if n.is_empty() {
        return Err("Type a name first.".into());
    }
    if !n.to_ascii_lowercase().ends_with(".mp4") {
        n.push_str(".mp4");
    }
    let bad = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if n.chars().any(|c| bad.contains(&c)) {
        return Err("The name cannot contain \\ / : * ? \" < > |.".into());
    }
    let parent = old.parent().unwrap_or_else(|| Path::new("."));
    let new_path = parent.join(&n);
    if new_path == old {
        return Ok(new_path);
    }
    // On Windows a case-only rename (Clip_1.mp4 -> clip_1.mp4) points at the same file, so
    // allow it and go through a temporary name to change the case on disk.
    let same_file = new_path.exists()
        && match (std::fs::canonicalize(old), std::fs::canonicalize(&new_path)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
    if new_path.exists() && !same_file {
        return Err(format!("A clip named {n} already exists."));
    }
    if same_file {
        let tmp = parent.join(format!(
            ".{}.rename.tmp",
            old.file_stem().and_then(|s| s.to_str()).unwrap_or("clip")
        ));
        std::fs::rename(old, &tmp).map_err(|e| format!("Rename failed: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &new_path) {
            let _ = std::fs::rename(&tmp, old);
            return Err(format!("Rename failed: {e}"));
        }
        return Ok(new_path);
    }
    std::fs::rename(old, &new_path).map_err(|e| format!("Rename failed: {e}"))?;
    Ok(new_path)
}

fn delete_clip(path: &Path) -> Result<(), String> {
    // Only delete inside the clips folder.
    std::fs::remove_file(path).map_err(|e| format!("Delete failed: {e}"))?;
    Ok(())
}

pub fn ui(app: &mut SynapsisApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    if app.clips_ui.refresh_at.elapsed() >= Duration::from_secs(2) {
        app.clips_ui.refresh_at = Instant::now();
        refresh_clips(app);
    }
    let ffmpeg = app.ffmpeg_path();
    let ffmpeg_ok = ffmpeg.is_some();
    let cfg = app.data.settings.clips.clone();
    let dir = clipper::clips_dir(&cfg);
    let dir_display = dir.display().to_string();

    // ------------------------------------------------------------------ Header
    let mut save_now = false;
    let mut toggle_record = false;
    let mut open_dir = false;
    let mut open_ffmpeg = false;
    page_header(
        ui,
        "Cortex",
        "Clips",
        "Game clipping with a RAM replay buffer. The last seconds stay in memory; a hotkey writes the clip.",
        |ui| {
            // The features below need FFmpeg: while it is missing they are disabled and
            // the button at the top opens the FFmpeg window again.
            ui.add_enabled_ui(ffmpeg_ok, |ui| {
                if primary_button(ui, "Save clip now").on_disabled_hover_text("Needs FFmpeg. Use the Set up FFmpeg button at the top of this tab.").clicked() {
                    save_now = true;
                }
                let rec_text = if app.clipper.is_recording() { "Stop recording" } else { "Start recording" };
                if secondary_button(ui, rec_text).on_disabled_hover_text("Needs FFmpeg. Use the Set up FFmpeg button at the top of this tab.").clicked() {
                    toggle_record = true;
                }
            });
            if secondary_button(ui, "Open clips folder").clicked() {
                open_dir = true;
            }
            let setup_tip = if ffmpeg_ok {
                "FFmpeg is available. Open the FFmpeg window to check PATH again or install a fresh copy."
            } else {
                "FFmpeg is needed for game clips. Open the FFmpeg window to add it to PATH or download and install it."
            };
            let setup = if ffmpeg_ok { secondary_button(ui, "FFmpeg setup") } else { primary_button(ui, "Set up FFmpeg (needed)") };
            if setup.on_hover_text(setup_tip).clicked() {
                open_ffmpeg = true;
            }
        },
    );
    #[cfg(target_os = "linux")]
    if let Some(evdev_note) = crate::driver::platform::input_access_note() {
        ui.label(
            RichText::new(format!("Clip hotkeys and macro triggers need read-only /dev/input access: {evdev_note}"))
                .size(11.5)
                .color(amber()),
        );
        ui.add_space(4.0);
    }
    if open_ffmpeg {
        super::ffmpeg_setup::open_modal(app);
        return;
    }
    if !ffmpeg_ok {
        banner(
            ui,
            amber(),
            "FFmpeg needed",
            "Game clips need FFmpeg. These features are off and marked as needing FFmpeg: the replay buffer, Save clip now, Start/Stop recording, the clip hotkeys, clip thumbnails and clip details. The button above opens the FFmpeg window to add FFmpeg to PATH or download and install it. The clip list, Play, Open in folder, Rename, Delete and every other page work without FFmpeg.",
        );
        ui.add_space(8.0);
    }

    // ------------------------------------------------------------ Status cards
    let buffer_on = app.clipper.is_buffering();
    let recording = app.clipper.is_recording();
    let game = app.clipper.active_game().map(|s| s.to_string());
    let cap_gb = cfg.storage_cap_gb.max(0.01) as f64;
    let used_pct = (app.clips_ui.storage_used as f64 / (cap_gb * 1024.0 * 1024.0 * 1024.0) * 100.0).clamp(0.0, 100.0) as f32;

    let avail = ui.available_width();
    let cols = if avail > 980.0 { 4.0 } else { 2.0 };
    let gap = 12.0;
    let tile_w = ((avail.min(1280.0) - gap * (cols - 1.0)) / cols).max(200.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        let buffer_state = if !ffmpeg_ok {
            "Needs FFmpeg".into()
        } else if buffer_on {
            format!("On, {:.0} s buffered", app.clipper.buffer_seconds())
        } else if recording {
            "Recording".into()
        } else if cfg.buffer_enabled {
            "Armed, waiting".into()
        } else {
            "Off".into()
        };
        let buffer_sub = if !ffmpeg_ok {
            "Off until FFmpeg is set up (button at top)".into()
        } else if cfg.buffer_enabled {
            format!("{:.1} MB in RAM · ffmpeg {:.1}% of one core", app.clipper.buffer_mb(), app.clipper.buffer_cpu.process_percent)
        } else {
            "Turn the buffer on below".into()
        };
        let buffer_color = if !ffmpeg_ok { amber() } else if buffer_on { accent() } else { muted_fg() };
        stat_tile(ui, tile_w, "REPLAY BUFFER", &buffer_state, &buffer_sub, buffer_color);
        let game_text = game.clone().unwrap_or_else(|| "No known game".into());
        let game_sub = if !ffmpeg_ok { "Game detection also waits for FFmpeg" } else if game.is_some() { "In the foreground now" } else if cfg.games_only { "Buffer waits for a known game" } else { "Buffer works for everything" };
        stat_tile(ui, tile_w, "ACTIVE GAME", &game_text, game_sub, if game.is_some() && ffmpeg_ok { accent() } else { muted_fg() });
        let rec_text = if !ffmpeg_ok { "Needs FFmpeg".into() } else if recording { format!("REC {}", fmt_len(app.clipper.record_seconds())) } else { "Idle".into() };
        let rec_sub = if !ffmpeg_ok { "Off until FFmpeg is set up (button at top)".into() } else { format!("{} · {} fps target", cfg.hotkey_record, 60) };
        stat_tile(ui, tile_w, "RECORDING", &rec_text, &rec_sub, if !ffmpeg_ok { amber() } else if recording { red() } else { muted_fg() });
        let store_text = format!("{} clips · {}", app.clips_ui.storage_files, human_size(app.clips_ui.storage_used));
        let store_sub = format!("Cap {:.2} GB · oldest removed first ({:.0}% used)", cfg.storage_cap_gb, used_pct);
        stat_tile(ui, tile_w, "CLIP STORAGE", &store_text, &store_sub, if used_pct > 90.0 { amber() } else { cyan() });
    });

    if ffmpeg_ok {
        if let Some(err) = &app.clipper.buffer_failed {
            ui.add_space(8.0);
            banner(ui, amber(), "Replay buffer", err);
        }
    }
    if ffmpeg_ok && cfg.buffer_enabled && cfg.games_only && !buffer_on && game.is_none() {
        ui.add_space(8.0);
        ui.label(note(ui, &format!("Buffer is on and waits for a known game in the foreground (for example cs2.exe, valorant.exe, GTA5.exe). Current foreground app: {}. Turn \"Games only\" off to buffer everything.", clipper::foreground_exe().unwrap_or_else(|| "desktop".into()))));
    }

    ui.add_space(12.0);

    // ------------------------------------------------------- Settings + status
    let max_w = avail.min(1280.0);
    ui.set_max_width(max_w);
    let two_cols = max_w > 900.0;
    if two_cols {
        ui.columns(2, |cols_ui| {
            settings_card(app, &mut cols_ui[0], &cfg, &dir_display, ffmpeg_ok);
            how_card(app, &mut cols_ui[1], &cfg);
        });
    } else {
        settings_card(app, ui, &cfg, &dir_display, ffmpeg_ok);
        how_card(app, ui, &cfg);
    }
    ui.add_space(12.0);

    // ----------------------------------------------------------------- Clips
    section_label(ui, &format!("SAVED CLIPS ({})", app.clips_ui.clips.len()));
    ui.label(note(ui, &format!("Folder: {dir_display}. Every clip is a real capture; thumbnails come from the file's first frame.")));
    ui.add_space(6.0);
    if app.clips_ui.clips.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(max_w - 24.0);
            ui.label(h3("No clips yet"));
            ui.label(body("Turn the replay buffer on, then press the clip hotkey (default Ctrl+Alt+C) during a game, or use Start recording and Stop recording."));
        });
    }

    let clips = app.clips_ui.clips.clone();
    let mut action: Option<Action> = None;
    for clip in &clips {
        if let Some(ff) = &ffmpeg {
            load_thumbnail(ctx, app, &clip.path, ff);
        }
        let thumb = app.clips_ui.thumbs.get(&clip.path).cloned();
        let card = card_frame().show(ui, |ui| {
            ui.set_width(max_w - 24.0);
            ui.horizontal(|ui| {
                // Thumbnail 192x108 or a plain placeholder.
                let (rect, _) = ui.allocate_exact_size(egui::vec2(192.0, 108.0), egui::Sense::hover());
                if let Some(t) = &thumb {
                    ui.painter().image(
                        t.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().rect_filled(rect, 6.0, input_bg());
                    let label = if ffmpeg_ok { "NO THUMBNAIL" } else { "NEEDS FFMPEG" };
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), if ffmpeg_ok { muted_fg() } else { amber() });
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    let editing = matches!(&app.clips_ui.renaming, Some((p, _)) if p == &clip.path);
                    if editing {
                        if let Some((p, name)) = &mut app.clips_ui.renaming {
                            if p == &clip.path {
                                ui.horizontal(|ui| {
                                    let resp = ui.add(egui::TextEdit::singleline(name).desired_width(320.0));
                                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if enter || primary_button(ui, "Rename").clicked() {
                                        action = Some(Action::Rename(p.clone(), name.clone()));
                                    }
                                    if secondary_button(ui, "Cancel").clicked() {
                                        action = Some(Action::CancelRename);
                                    }
                                });
                            }
                        }
                    } else {
                        ui.label(h3(&clip.name));
                    }
                    let kind = if clip.name.to_ascii_uppercase().starts_with("REC_") { "Manual recording" } else { "Replay buffer clip" };
                    let res = if clip.width > 0 { format!("{}x{}", clip.width, clip.height) } else { "resolution unknown".into() };
                    ui.label(body(format!("{} · {} · {} · {}", kind, fmt_len(clip.seconds), human_size(clip.size_bytes), res)));
                    ui.label(note(ui, &format!("{:.1} s · {}", clip.seconds, clip.path.display())));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if secondary_button(ui, "Play").clicked() {
                            action = Some(Action::Play(clip.path.clone()));
                        }
                        if secondary_button(ui, "Open in folder").clicked() {
                            action = Some(Action::Reveal(clip.path.clone()));
                        }
                        if secondary_button(ui, "Rename").clicked() {
                            action = Some(Action::StartRename(clip.path.clone(), clip.name.clone()));
                        }
                        if danger_button(ui, "Delete").clicked() {
                            action = Some(Action::Delete(clip.path.clone()));
                        }
                    });
                });
            });
        });
        let _ = card;
        ui.add_space(8.0);
    }

    // ---------------------------------------------------------------- Actions
    if save_now || toggle_record || open_dir {
        match ffmpeg.clone() {
            Some(ff) => {
                if save_now {
                    // The clip engine handles this in its tick: it saves at once when the
                    // buffer has video, or starts/fills the buffer and saves automatically.
                    app.clipper.request_save_clip();
                }
                if toggle_record {
                    if app.clipper.is_recording() {
                        match app.clipper.stop_record(&cfg, &ff) {
                            Ok((path, info)) => {
                                let msg = format!("Recording saved: {} ({:.1} s, {})", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), info.seconds, human_size(info.size_bytes));
                                app.notify_clip_saved(&msg);
                                log_cap_removed(app);
                                refresh_clips(app);
                            }
                            Err(e) => app.err(format!("Recording failed: {e}")),
                        }
                    } else {
                        app.clipper.stop_buffer();
                        match app.clipper.start_record(&cfg, &app.store.dir, &ff) {
                            Ok(()) => app.info(format!("Recording started. Press {} or Stop recording to finish.", cfg.hotkey_record)),
                            Err(e) => app.err(format!("Recording could not start: {e}")),
                        }
                    }
                }
                if open_dir {
                    open_folder(&clipper::clips_dir(&cfg));
                }
            }
            None => app.err("Game clips need FFmpeg. Use the Set up FFmpeg button at the top of the Clips tab to add it to PATH or install it."),
        }
    }

    if let Some(a) = action {
        match a {
            Action::Play(p) => open_path(&p, false),
            Action::Reveal(p) => open_path(&p, true),
            Action::StartRename(p, n) => app.clips_ui.renaming = Some((p, n)),
            Action::CancelRename => app.clips_ui.renaming = None,
            Action::Rename(p, n) => match rename_clip(&p, &n) {
                Ok(new_path) => {
                    app.clips_ui.renaming = None;
                    app.engine.log(LogLevel::Info, format!("Clip renamed: {} -> {}", p.display(), new_path.display()));
                    app.ok(format!("Renamed to {}", new_path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
                    refresh_clips(app);
                }
                Err(e) => app.err(e),
            },
            Action::Delete(p) => {
                // Confirm by requiring the clip to be inside the clips folder.
                let in_folder = p.parent().map(|par| par == clipper::clips_dir(&cfg)).unwrap_or(false);
                if !in_folder {
                    app.err("Delete refused: the file is not in the clips folder.");
                } else {
                    match delete_clip(&p) {
                        Ok(()) => {
                            app.engine.log(LogLevel::Info, format!("Clip deleted: {}", p.display()));
                            app.ok(format!("Deleted {}", p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
                            refresh_clips(app);
                        }
                        Err(e) => app.err(e),
                    }
                }
            }
        }
    }
}

fn log_cap_removed(app: &mut SynapsisApp) {
    let removed = std::mem::take(&mut app.clipper.last_removed);
    for p in removed {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        app.engine.log(LogLevel::Info, format!("Storage cap: removed oldest clip {name}"));
    }
}

enum Action {
    Play(PathBuf),
    Reveal(PathBuf),
    StartRename(PathBuf, String),
    CancelRename,
    Rename(PathBuf, String),
    Delete(PathBuf),
}

fn settings_card(app: &mut SynapsisApp, ui: &mut egui::Ui, cfg: &ClipSettings, dir_display: &str, ffmpeg_ok: bool) {
    let mut c = cfg.clone();
    let mut changed = false;
    if !ffmpeg_ok {
        // Needs-FFmpeg features are off: the clipping settings are not shown or editable
        // until FFmpeg is available again.
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading_row(ui, "CLIPPING SETTINGS", "Saved with the app data. Changes apply at once.");
            ui.add_space(4.0);
            ui.label(RichText::new("NEEDS FFMPEG").size(11.5).strong().color(amber()));
            ui.label(body("Clipping settings are off until FFmpeg is set up: replay buffer, clip length, quality preset, audio, clip hotkeys and the clip saved notice all need FFmpeg. Saved values are kept. Use the Set up FFmpeg button at the top of this tab to add FFmpeg to PATH or download and install it."));
        });
        return;
    }
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "CLIPPING SETTINGS", "These settings are saved with the app data. Changes apply at once.");
        ui.add_space(4.0);

        ui.label(label("REPLAY BUFFER"));
        if razer_toggle(ui, &mut c.buffer_enabled, "Replay buffer on") {
            changed = true;
        }
        ui.add_space(2.0);
        let mut games_only = c.games_only;
        if choice_chips(ui, &mut games_only, &[(true, "Games only"), (false, "Everything")]) {
            c.games_only = games_only;
            changed = true;
        }
        ui.label(note(ui, "Games only: the buffer arms when a known game is in the foreground and pauses when you leave it. Everything: it runs all the time while this setting is on."));
        ui.add_space(4.0);
        if cfg.buffer_enabled && !app.clipper.is_buffering() && !c.buffer_enabled {
            app.data.settings.clips.buffer_enabled = false;
        }
        ui.add_space(6.0);

        ui.label(label("CLIP LENGTH (SECONDS)"));
        let mut secs = c.seconds;
        if choice_chips(ui, &mut secs, &[(15, "15 s"), (30, "30 s"), (60, "60 s"), (120, "120 s")]) {
            c.seconds = secs;
            changed = true;
        }
        ui.add_space(6.0);

        ui.label(label("QUALITY PRESET"));
        let mut q = c.quality.as_str();
        let mut q_sel = match q {
            "speed" => 0u8,
            "balanced" => 1,
            _ => 2,
        };
        if choice_chips(ui, &mut q_sel, &[(0u8, "Speed"), (1u8, "Balanced"), (2u8, "Quality")]) {
            c.quality = ["speed", "balanced", "quality"][q_sel as usize].to_string();
            changed = true;
        }
        q = c.quality.as_str();
        let mut enc_amf = c.encoder != "x264";
        if choice_chips(ui, &mut enc_amf, &[(true, "GPU (AMF H.264)"), (false, "CPU (x264 fallback)")]) {
            c.encoder = if enc_amf { "amf".into() } else { "x264".into() };
            changed = true;
        }
        let mut br = c.bitrate_mbps as f32;
        if razer_slider(ui, &mut br, 5.0, 50.0, ui.available_width().min(420.0), "5", "50", 0) {
            c.bitrate_mbps = br.round().clamp(5.0, 50.0) as u32;
            changed = true;
        }
        ui.label(note(ui, &format!("Bitrate {} Mbps · 1920x1080 · 60 fps target · capture: DXGI Desktop Duplication (GPU scale/convert) when it delivers frames, else GDI fallback · 2 fps while the screen is idle · encoder {}.", c.bitrate_mbps, if c.encoder == "x264" { "libx264" } else { "h264_amf" })));
        ui.add_space(6.0);

        ui.label(label("AUDIO"));
        if razer_toggle(ui, &mut c.mic_enabled, "Microphone in clips") {
            changed = true;
        }
        let mut mv = c.mic_volume.min(200) as f32;
        if razer_slider(ui, &mut mv, 0.0, 200.0, ui.available_width().min(420.0), "Off", "200%", 0) {
            c.mic_volume = mv.round().clamp(0.0, 200.0) as u8;
            changed = true;
        }
        ui.label(note(ui, "Mic volume for the clip: 100% = as captured, 50% = -6 dB, 200% = +6 dB. The microphone is AAC track 1. Game sound is captured with WASAPI loopback from the default Windows playback endpoint and muxed as AAC track 2 (no loopback device is needed)."));
        ui.add_space(6.0);

        ui.label(label("HOTKEYS"));
        ui.horizontal(|ui| {
            ui.label(body("Save clip:"));
            if ui.add(egui::TextEdit::singleline(&mut c.hotkey_clip).desired_width(130.0)).changed() {
                changed = true;
            }
            ui.label(body("Start/stop recording:"));
            if ui.add(egui::TextEdit::singleline(&mut c.hotkey_record).desired_width(130.0)).changed() {
                changed = true;
            }
        });
        let clip_hk_ok = crate::clipper::parse_hotkey(&c.hotkey_clip).is_some();
        let rec_hk_ok = crate::clipper::parse_hotkey(&c.hotkey_record).is_some();
        if !clip_hk_ok || !rec_hk_ok {
            let mut bad: Vec<String> = Vec::new();
            if !clip_hk_ok {
                bad.push(format!("Save clip '{}'", c.hotkey_clip));
            }
            if !rec_hk_ok {
                bad.push(format!("Start/stop recording '{}'", c.hotkey_record));
            }
            ui.label(RichText::new(format!(
                "Not a valid hotkey: {}. Use Ctrl, Alt and/or Shift plus one letter A-Z or digit 0-9 (for example Ctrl+Alt+C). An invalid hotkey never fires.",
                bad.join(" and ")
            )).size(11.5).color(amber()));
        }
        ui.label(note(ui, "Format: Ctrl+Alt+C. The hotkeys work while the app runs in the background. At least one of Ctrl, Alt or Shift plus one letter A-Z or digit 0-9. Both hotkeys must parse or they do nothing."));
        ui.add_space(6.0);

        ui.label(label("SAVE FOLDER"));
        let mut folder = if c.save_dir.trim().is_empty() { dir_display.to_string() } else { c.save_dir.clone() };
        ui.horizontal(|ui| {
            if ui.add(egui::TextEdit::singleline(&mut folder).desired_width(340.0)).changed() {
                c.save_dir = folder.clone();
                changed = true;
            }
            if secondary_button(ui, "Use default").clicked() {
                c.save_dir.clear();
                changed = true;
            }
        });
        ui.label(note(ui, "Default: Videos\\Synapsis\\Clips. An empty box uses the default."));
        ui.add_space(6.0);

        ui.label(label("STORAGE"));
        let mut cap = c.storage_cap_gb;
        if razer_slider(ui, &mut cap, 0.01, 100.0, ui.available_width().min(420.0), "0.01 GB", "100 GB", 2) {
            c.storage_cap_gb = cap.clamp(0.01, 100.0);
            changed = true;
        }
        ui.label(note(ui, &format!("Storage cap {:.2} GB. When the folder is over the cap, the oldest clips are removed first.", c.storage_cap_gb)));
        if razer_toggle(ui, &mut c.show_notice, "Show the small \"clip saved\" notice") {
            changed = true;
        }
    });
    if changed {
        let buffer_turned_off = cfg.buffer_enabled && !c.buffer_enabled;
        let buffer_changed = cfg.buffer_enabled != c.buffer_enabled || cfg.games_only != c.games_only || cfg.seconds != c.seconds || cfg.bitrate_mbps != c.bitrate_mbps || cfg.quality != c.quality || cfg.mic_enabled != c.mic_enabled || cfg.mic_volume != c.mic_volume || cfg.encoder != c.encoder;
        app.data.settings.clips = c;
        app.dirty();
        if buffer_turned_off || buffer_changed {
            // Restart the buffer on the next tick with the new settings.
            app.clipper.stop_buffer();
            app.clipper.buffer_failed = None;
        }
    }
}

fn how_card(app: &mut SynapsisApp, ui: &mut egui::Ui, cfg: &ClipSettings) {
    let _ = app;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        card_heading_row(ui, "HOW IT WORKS", "Light on the PC: capture -> GPU H.264 -> RAM ring -> MP4 on save.");
        ui.add_space(4.0);
        kv_row(ui, "Capture", "DXGI Desktop Duplication on the GPU (AMF vpp_amf scale to 1920x1080); 2 fps idle / 60 fps on motion; GDI fallback when locked");
        kv_row(ui, "Encoder", if cfg.encoder == "x264" { "libx264 (CPU)" } else { "AMD AMF h264_amf (GPU)" });
        kv_row(ui, "Output", "1920x1080, 60 fps target, H.264 + AAC mic + AAC game sound, MP4");
        kv_row(ui, "Game sound", "WASAPI loopback of the default playback endpoint (separate AAC track)");
        kv_row(ui, "Replay buffer", &format!("Last {} s in RAM only, about {} MB at {} Mbps", cfg.seconds, (cfg.bitrate_mbps as u64 * cfg.seconds as u64 * 125_000 / 1_000_000), cfg.bitrate_mbps));
        kv_row(ui, "Save clip", &format!("{} cuts the last {} s from RAM and remuxes to MP4", cfg.hotkey_clip, cfg.seconds));
        kv_row(ui, "Recording", &format!("{} starts and stops a full manual recording", cfg.hotkey_record));
        kv_row(ui, "Game detection", "Foreground process name checked against the built-in known-game list");
        kv_row(ui, "Clip notice", "Small in-app notice at the bottom right when a clip is saved");
        ui.add_space(4.0);
        ui.label(note(ui, "The replay buffer writes nothing to disk while it runs. Only the saved clip is written. Manual recordings write a temporary file in the data folder and the final MP4 in the clips folder."));
    });
}
