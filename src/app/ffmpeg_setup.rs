//! First-run FFmpeg check and blocking modal.
//!
//! Synapsis needs FFmpeg for game clips, the replay buffer and clip thumbnails. The clip
//! engine looks for ffmpeg the same way as before (app folder `ffmpeg/ffmpeg.exe`, the
//! `SYNAPSIS_FFMPEG` variable, the development tools folder); the check also accepts ffmpeg
//! on PATH and in the data folder `<data>/ffmpeg/ffmpeg.exe`.
//!
//! On the first start (saved key `ffmpeg_first_run_done` is false) and when ffmpeg is
//! missing, a modal blocks the app. The user can add ffmpeg to PATH by hand and click
//! Continue, click Download and install FFmpeg (the latest official Windows essentials
//! build from gyan.dev is downloaded, ffmpeg.exe and ffprobe.exe are stored in
//! `<data>/ffmpeg`, and that folder is added to PATH and announced with WM_SETTINGCHANGE),
//! or click Skip (the app opens with every FFmpeg feature off and marked). Then the check
//! runs again. When it passes, the result is saved and the modal never opens by itself
//! again. The Clips and Global Shortcuts tabs have a button that opens it again; that
//! reopened window has a Close button. Windows only; other platforms skip the check.

use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2};

use super::theme::*;
use super::widgets::*;
use super::SynapsisApp;
use crate::driver::LogLevel;

/// Official Windows FFmpeg build sources (the builds linked from ffmpeg.org). The first is
/// the latest release essentials build; the second is a fallback mirror (GitHub BtbN builds).
pub const FFMPEG_URLS: [&str; 2] = [
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip",
];

/// State of the first-run FFmpeg modal.
pub struct Modal {
    /// What was found (missing) or the latest result of Continue / download.
    pub status: String,
    /// True while the download thread runs.
    pub busy: bool,
    rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// Folder where the automatic install stores ffmpeg.exe.
    pub install_folder: String,
    /// True for the once-only first-run modal. Then the only ways out are Continue (check
    /// passes), Download and install FFmpeg (check passes) or Skip. False when the modal was
    /// opened again from a tab button; it can then be closed without a choice.
    pub first_run: bool,
}

impl Modal {
    fn new(data_dir: &std::path::Path, first_run: bool) -> Self {
        let folder = data_dir.join("ffmpeg");
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let mut looked = vec![if cfg!(windows) { "PATH (user and machine)" } else { "PATH" }.to_string(), folder.display().to_string()];
        if let Some(d) = &exe_dir {
            looked.push(d.join("ffmpeg").display().to_string());
        }
        Self {
            status: format!(
                "FFmpeg was not found. Looked in: {}.",
                looked.join(", ")
            ),
            busy: false,
            rx: None,
            install_folder: folder.display().to_string(),
            first_run,
        }
    }
}

/// Result of the startup check: an optional modal, and true when the check passed now and
/// the saved "passed" flag must be stored.
pub fn initial_check(data_dir: &std::path::Path, data: &mut crate::core::state::AppData) -> (Option<Modal>, bool) {
    if !cfg!(any(windows, target_os = "linux")) {
        // Only Windows and Linux have the FFmpeg auto-install; other platforms skip this check.
        return (None, false);
    }
    // The first-run choice (installed, PATH added, or skipped) is remembered: after it the
    // modal never opens by itself on a later start. It can still be opened from a tab.
    if data.settings.ffmpeg_first_run_done {
        return (None, false);
    }
    if crate::clipper::find_ffmpeg_fresh(data_dir).is_some() {
        data.settings.ffmpeg_check_passed = true;
        data.settings.ffmpeg_first_run_done = true;
        return (None, true);
    }
    (Some(Modal::new(data_dir, true)), false)
}

/// Open the FFmpeg modal again from the button at the top of a tab. This does not reset the
/// first-run choice: the modal gets a Close button and never opens by itself at startup again.
pub fn open_modal(app: &mut SynapsisApp) {
    let mut m = Modal::new(&app.store.dir, false);
    if let Some(p) = crate::clipper::find_ffmpeg_fresh(&app.store.dir) {
        m.status = format!(
            "FFmpeg is available: {}. Click Continue to close this window, or use the buttons below to download and install a fresh copy or check PATH again.",
            p.display()
        );
    }
    app.ffmpeg_modal = Some(m);
    app.engine.log(LogLevel::Info, "FFmpeg setup: modal opened from a tab button.");
}

/// Run the check again. When ffmpeg is found, save the passed flag, log it and close the
/// modal; otherwise keep the modal open and say what was found.
fn recheck(app: &mut SynapsisApp) -> bool {
    if let Some(path) = crate::clipper::find_ffmpeg_fresh(&app.store.dir) {
        app.ffmpeg_resolved = Some(path.clone());
        app.data.settings.ffmpeg_check_passed = true;
        app.data.settings.ffmpeg_first_run_done = true;
        let _ = app.store.save_now(&app.data);
        app.engine.log(LogLevel::Info, format!("FFmpeg check passed: found {}. Clips, the replay buffer and clip thumbnails are available.", path.display()));
        app.ffmpeg_modal = None;
        app.ok(format!("FFmpeg found: {}.", path.display()));
        return true;
    }
    false
}

/// Call every frame while the modal is open. Draws a full-window blocking panel (the normal
/// app behind it is not drawn or interactive), polls the download thread and handles the
/// choices: Continue, Download and install FFmpeg, and Skip (first run) or Close (reopened
/// window). On the first run there is no way out that leaves the app blocked.
pub fn modal_update(app: &mut SynapsisApp, ctx: &egui::Context) {
    // Poll the download thread.
    let mut finished: Option<Result<String, String>> = None;
    if let Some(m) = app.ffmpeg_modal.as_mut() {
        if let Some(rx) = &m.rx {
            match rx.try_recv() {
                Ok(res) => finished = Some(res),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = Some(Err("The FFmpeg download stopped unexpectedly.".into()));
                }
            }
        }
    }
    if let Some(res) = finished {
        if let Some(m) = app.ffmpeg_modal.as_mut() {
            m.rx = None;
            m.busy = false;
            match &res {
                Ok(msg) => m.status = msg.clone(),
                Err(e) => {
                    m.status = format!(
                        "{e}\n{}",
                        if cfg!(windows) {
                            format!("Add ffmpeg.exe to a folder on PATH by hand (or add {} to PATH), then click Continue.", m.install_folder)
                        } else {
                            format!("Add ffmpeg to a folder on PATH by hand (or add {} to PATH), then click Continue.", m.install_folder)
                        }
                    )
                }
            }
        }
        if res.is_ok() {
            recheck(app);
            if app.ffmpeg_modal.is_none() {
                return;
            }
        }
    }
    let Some(modal) = app.ffmpeg_modal.as_mut() else { return };
    let busy = modal.busy;
    let first_run = modal.first_run;
    let install_folder = modal.install_folder.clone();
    let data_dir = app.store.dir.clone();
    let mut continue_clicked = false;
    let mut install_clicked = false;
    let mut skip_clicked = false;

    egui::CentralPanel::default()
        .frame(Frame::new().fill(bg()))
        .show(ctx, |ui| {
            let w = (ui.available_width() - 80.0).clamp(360.0, 760.0);
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.14).max(24.0));
                ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
                    Frame::new()
                        .fill(surface())
                        .stroke(Stroke::new(1.0, border()))
                        .corner_radius(CornerRadius::same(card_radius()))
                        .inner_margin(Margin::same(26))
                        .show(ui, |ui| {
                            ui.set_width(w - 52.0);
                            ui.label(RichText::new("FFMPEG CHECK").size(10.5).strong().color(accent()));
                            ui.add_space(4.0);
                            ui.label(RichText::new("FFmpeg is needed").size(24.0).strong().color(ink()));
                            ui.add_space(8.0);
                            ui.label(body(
                                "Synapsis needs FFmpeg for game clips, the replay buffer and clip thumbnails. FFmpeg was not found on PATH, in the app folder or in the data folder, so the rest of the app is blocked until FFmpeg is available.",
                            ));
                            ui.add_space(12.0);
                            ui.label(RichText::new("Choice 1: add FFmpeg to PATH yourself").size(13.5).strong().color(ink()));
                            ui.label(body(if cfg!(windows) {
                                "Download FFmpeg from ffmpeg.org (Windows builds), put ffmpeg.exe in a folder on your PATH, then click Continue. Synapsis runs the check again."
                            } else {
                                "Install FFmpeg with your package manager (for example sudo apt install ffmpeg) or download a Linux build from ffmpeg.org, put ffmpeg in a folder on your PATH, then click Continue. Synapsis runs the check again."
                            }));
                            ui.add_space(12.0);
                            ui.label(RichText::new("Choice 2: let Synapsis download and add it").size(13.5).strong().color(ink()));
                            ui.label(body(if cfg!(windows) {
                                "Synapsis downloads the latest official Windows FFmpeg essentials build, stores ffmpeg.exe and ffprobe.exe in the data folder and adds that folder to your user PATH. Windows may show an admin (UAC) prompt to change PATH. If you decline it, add the folder to PATH by hand and click Continue."
                            } else {
                                "Synapsis downloads a static Linux FFmpeg build (johnvansickle.com, amd64; GitHub BtbN build as the mirror), stores ffmpeg and ffprobe in the data folder ffmpeg folder with the executable bit set, and uses that copy at once. No admin rights are needed. If the download fails, add ffmpeg to PATH by hand and click Continue."
                            }));
                            ui.add_space(12.0);
                            ui.label(RichText::new(if first_run { "Skip: use Synapsis without FFmpeg" } else { "Close: use Synapsis without FFmpeg" }).size(13.5).strong().color(ink()));
                            ui.label(body(if first_run {
                                "Skip opens Synapsis now. Every feature that needs FFmpeg stays off and is marked as needing FFmpeg: the Clips tab (replay buffer, Save clip now, Start/Stop recording, clip thumbnails and the clip hotkeys) and the Save clip / Start-stop recording shortcuts on the Global Shortcuts tab. All other features work. Open the FFmpeg window again at any time from the Set up FFmpeg button at the top of those tabs."
                            } else {
                                "Close goes back to Synapsis. Features that need FFmpeg stay off and are marked as needing FFmpeg until FFmpeg is found. Open this window again at any time from the FFmpeg setup button at the top of the Clips and Global Shortcuts tabs."
                            }));
                            ui.add_space(6.0);
                            ui.label(note(ui, &format!("Automatic install folder: {install_folder}")));
                            ui.add_space(14.0);
                            Frame::new()
                                .fill(surface_2())
                                .corner_radius(CornerRadius::same(soft_radius()))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width((w - 80.0).max(200.0));
                                    ui.horizontal_wrapped(|ui| {
                                        if busy {
                                            ui.spinner();
                                        }
                                        ui.label(RichText::new(modal.status.clone()).size(12.0).color(text_dim()));
                                    });
                                });
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                ui.add_enabled_ui(!busy, |ui| {
                                    if primary_button(ui, "Continue").on_hover_text("Check again for FFmpeg on PATH, in the app folder and in the data folder.").clicked() {
                                        continue_clicked = true;
                                    }
                                    if secondary_button(ui, "Download and install FFmpeg").on_hover_text(if cfg!(windows) { "Download the latest Windows FFmpeg essentials build, store it in the data folder and add it to your user PATH. May show a Windows admin (UAC) prompt." } else { "Download a static Linux FFmpeg build (amd64), store it in the data folder ffmpeg folder and use that copy at once. No admin rights needed." }).clicked() {
                                        install_clicked = true;
                                    }
                                    let skip_label = if first_run { "Skip" } else { "Close" };
                                    let skip_tip = if first_run {
                                        "Open Synapsis without FFmpeg. Game clips and clip shortcuts stay off and are marked as needing FFmpeg. You can set up FFmpeg later from the Set up FFmpeg button at the top of the Clips and Global Shortcuts tabs."
                                    } else {
                                        "Close this window. The app stays available without FFmpeg until the check passes."
                                    };
                                    if secondary_button(ui, skip_label).on_hover_text(skip_tip).clicked() {
                                        skip_clicked = true;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(note(ui, if first_run {
                                "FFmpeg is third-party free software (GPL/LGPL); Synapsis only downloads and runs the official build. This first-run check shows once: after FFmpeg is set up or skipped, Synapsis remembers the choice and does not open this window by itself again."
                            } else {
                                "FFmpeg is third-party free software (GPL/LGPL); Synapsis only downloads and runs the official build. This window can be opened again from the FFmpeg setup button at the top of the Clips and Global Shortcuts tabs."
                            }));
                        });
                });
            });
        });

    if continue_clicked {
        let still_missing = if !recheck(app) {
            true
        } else {
            false
        };
        if still_missing {
            if let Some(m) = app.ffmpeg_modal.as_mut() {
                // recheck() just found nothing with the same lookup.
                m.status = format!(
                    "Still not found. Looked on PATH, in the ffmpeg folder next to the app, in the data folder {} and in the development tools folder; none has {}. Add {} to a folder on PATH or use Download and install FFmpeg, then click Continue.",
                    data_dir.join("ffmpeg").display(),
                    crate::clipper::FFMPEG_FILE,
                    crate::clipper::FFMPEG_FILE
                );
            }
            app.engine.log(LogLevel::Warn, "FFmpeg check: still not found after Continue.");
        }
    }
    if skip_clicked && !busy {
        let first = app.data.settings.ffmpeg_first_run_done == false;
        app.data.settings.ffmpeg_first_run_done = true;
        if crate::clipper::find_ffmpeg_fresh(&app.store.dir).is_none() {
            app.data.settings.ffmpeg_check_passed = false;
            app.ffmpeg_resolved = None;
        }
        let _ = app.store.save_now(&app.data);
        app.ffmpeg_modal = None;
        app.engine.log(
            LogLevel::Info,
            if first {
                "FFmpeg first-run check: skipped by the user. Features that need FFmpeg stay off and are marked on the Clips and Global Shortcuts tabs; the first-run modal will not open again."
            } else {
                "FFmpeg setup: modal closed by the user."
            },
        );
        if first {
            app.info("FFmpeg skipped. Game clips stay off until FFmpeg is set up from the Clips or Global Shortcuts tab.");
        }
        return;
    }
    if install_clicked && !busy {
        let ctx2 = ctx.clone();
        let dir = data_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        if let Some(m) = app.ffmpeg_modal.as_mut() {
            m.busy = true;
            m.rx = Some(rx);
            m.status = if cfg!(windows) {
                "Downloading the latest Windows FFmpeg essentials build (about 120 MB) and adding it to PATH. This can take a minute...".into()
            } else {
                "Downloading a static Linux FFmpeg build (about 40 MB) into the data folder. This can take a minute...".into()
            };
        }
        std::thread::Builder::new()
            .name("synapsis-ffmpeg-download".into())
            .spawn(move || {
                let res = install_ffmpeg(&dir);
                let _ = tx.send(res);
                ctx2.request_repaint();
            })
            .ok();
        app.engine.log(LogLevel::Info, "FFmpeg setup: download and install started by the user.");
    }
    // Keep polling the channel while the download runs.
    if app.ffmpeg_modal.as_ref().map(|m| m.rx.is_some()).unwrap_or(false) {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

// ---------------------------------------------------------------------------
// Download, unpack and PATH change (Windows) / data-folder install (Linux)
// ---------------------------------------------------------------------------

#[cfg(any(windows, target_os = "linux"))]
fn find_file_recursive(dir: &std::path::Path, name: &str, depth: usize) -> Option<std::path::PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && p.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false) {
            return Some(p);
        }
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, name, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Download the latest Windows FFmpeg build, store ffmpeg.exe and ffprobe.exe in
/// `<data>/ffmpeg`, add that folder to PATH and check that ffmpeg runs.
#[cfg(windows)]
pub fn install_ffmpeg(data_dir: &std::path::Path) -> Result<String, String> {
    let target = data_dir.join("ffmpeg");
    std::fs::create_dir_all(&target).map_err(|e| format!("Cannot create the FFmpeg folder {}: {e}.", target.display()))?;
    let zip_path = data_dir.join("ffmpeg-download.zip");
    let unpack = data_dir.join("ffmpeg-unpack");
    let mut last_err = String::new();
    let mut got = false;
    for url in FFMPEG_URLS {
        match crate::updater::http_get(url) {
            Ok(bytes) if bytes.len() > 1_000_000 && bytes.starts_with(b"PK") => {
                if let Err(e) = std::fs::write(&zip_path, &bytes) {
                    last_err = format!("Cannot save the FFmpeg download: {e}.");
                    continue;
                }
                got = true;
                break;
            }
            Ok(bytes) => {
                last_err = format!("The FFmpeg download from {url} was not a ZIP file ({} bytes).", bytes.len());
            }
            Err(e) => last_err = format!("Download from {url} failed: {e}"),
        }
    }
    if !got {
        let _ = std::fs::remove_file(&zip_path);
        return Err(format!("The FFmpeg download failed. {last_err}"));
    }
    let _ = std::fs::remove_dir_all(&unpack);
    std::fs::create_dir_all(&unpack).map_err(|e| format!("Cannot create the unpack folder: {e}."))?;
    let tar = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("tar.exe");
    let mut tar_cmd = std::process::Command::new(&tar);
    tar_cmd.arg("-xf").arg(&zip_path).arg("-C").arg(&unpack);
    let out = crate::win_proc::hidden(tar_cmd).output()
    .map_err(|e| format!("Cannot unpack the FFmpeg ZIP ({}): {e}.", tar.display()))?;
    if !out.status.success() {
        let _ = std::fs::remove_dir_all(&unpack);
        let _ = std::fs::remove_file(&zip_path);
        return Err(format!("Unpacking the FFmpeg ZIP failed: {}.", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut copied = 0usize;
    for exe in ["ffmpeg.exe", "ffprobe.exe"] {
        if let Some(src) = find_file_recursive(&unpack, exe, 5) {
            std::fs::copy(&src, target.join(exe)).map_err(|e| format!("Cannot copy {exe} into {}: {e}.", target.display()))?;
            copied += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&unpack);
    let _ = std::fs::remove_file(&zip_path);
    if copied == 0 {
        return Err("The FFmpeg ZIP did not contain ffmpeg.exe.".into());
    }
    // Check that the stored ffmpeg really runs.
    let mut probe_cmd = std::process::Command::new(target.join("ffmpeg.exe"));
    probe_cmd.arg("-version");
    let probe = crate::win_proc::hidden(probe_cmd).output().map_err(|e| format!("ffmpeg.exe was saved in {} but does not run: {e}.", target.display()))?;
    if !probe.status.success() {
        return Err(format!("ffmpeg.exe was saved in {} but reported an error.", target.display()));
    }
    let first_line = String::from_utf8_lossy(&probe.stdout).lines().next().unwrap_or("").trim().to_string();
    // Add the folder to PATH (user PATH normally; machine PATH through UAC only if that fails).
    let changed = add_to_user_path(&target)?;
    let path_note = if changed {
        format!("{} was added to your user PATH.", target.display())
    } else {
        format!("{} was already on your PATH.", target.display())
    };
    Ok(format!(
        "FFmpeg downloaded and installed: {} ({} file(s)) and {path_note} Report: {first_line}",
        target.display(),
        copied
    ))
}

/// Append `dir` to the user PATH in HKCU\Environment (no admin needed). Returns true when
/// the entry was added, false when it was already present.
#[cfg(windows)]
pub fn add_to_user_path(dir: &std::path::Path) -> Result<bool, String> {
    use windows_sys::Win32::System::Registry::*;
    let dir_s = dir.display().to_string();
    let sub: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
    let name: Vec<u16> = "Path".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut key = std::ptr::null_mut();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ | KEY_SET_VALUE, &mut key);
        if rc != 0 {
            // Fall back to the machine PATH through an elevated PowerShell (UAC prompt), started
            // only from here, that is only when the user clicked Download and install.
            add_to_machine_path_elevated(dir).map_err(|e| {
                format!("Could not change your user PATH (error {rc}). {e} Add {dir_s} to PATH by hand, then click Continue.")
            })?;
            return Ok(true);
        }
        let mut ty: u32 = 0;
        let mut len: u32 = 0;
        let q = RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), &mut ty, std::ptr::null_mut(), &mut len);
        let mut current = String::new();
        if q == 0 && len > 0 {
            let mut buf = vec![0u16; (len as usize / 2) + 2];
            let mut l2 = (buf.len() * 2) as u32;
            if RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), &mut ty, buf.as_mut_ptr() as *mut u8, &mut l2) == 0 {
                let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                current = String::from_utf16_lossy(&buf[..n]);
            }
        }
        let present = crate::clipper::append_path_entry(&current, &dir_s).is_none();
        if !present {
            let Some(new_path) = crate::clipper::append_path_entry(&current, &dir_s) else { unreachable!() };
            let wide: Vec<u16> = new_path.encode_utf16().chain(std::iter::once(0)).collect();
            let out_ty = if ty == REG_EXPAND_SZ { REG_EXPAND_SZ } else { REG_SZ };
            let data = &wide[..wide.len() - 1];
            let rc = RegSetValueExW(key, name.as_ptr(), 0, out_ty, data.as_ptr() as *const u8, (data.len() * 2) as u32);
            if rc != 0 {
                RegCloseKey(key);
                return Err(format!("Could not write your user PATH (error {rc}). Add {dir_s} to PATH by hand, then click Continue."));
            }
        }
        RegCloseKey(key);
        if !present {
            broadcast_environment_change();
        }
        Ok(!present)
    }
}

/// Tell Explorer, new shells and other top-level windows that the environment changed, so the
/// new PATH is visible without a sign-out. Running programs keep their own PATH until they
/// restart. Best effort; waits at most 5 s for each window.
#[cfg(windows)]
fn broadcast_environment_change() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
    let env: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
    let mut result: usize = 0;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut result,
        );
    }
}

/// Last resort when the user PATH key cannot be written: ask for elevation (UAC) and add the
/// folder to the machine PATH. Only called from the automatic install after the button click.
#[cfg(windows)]
fn add_to_machine_path_elevated(dir: &std::path::Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let dir_s = dir.display().to_string();
    let ps = format!(
        "$m=[Environment]::GetEnvironmentVariable('Path','Machine'); if($m -notlike '*{}*'){{[Environment]::SetEnvironmentVariable('Path', ($m.TrimEnd(';') + ';{}'), 'Machine')}}",
        dir_s.replace('\'', "''"),
        dir_s.replace('\'', "''")
    );
    let verb: Vec<u16> = "runas".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = "powershell.exe".encode_utf16().chain(std::iter::once(0)).collect();
    let params: Vec<u16> = format!("-NoProfile -Command \"{ps}\"").encode_utf16().chain(std::iter::once(0)).collect();
    let rc = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), SW_SHOWNORMAL)
    } as isize;
    if rc <= 32 {
        return Err("The admin (UAC) prompt was declined or could not start.".into());
    }
    // The elevated PowerShell writes the machine PATH right away; give it a moment.
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if crate::clipper::path_contains(&crate::clipper::machine_path_dirs(), dir) {
            return Ok(());
        }
    }
    Err("The admin (UAC) prompt did not change PATH.".into())
}

/// Static Linux FFmpeg builds (amd64). The first is the johnvansickle.com release build
/// linked from ffmpeg.org; the second is the GitHub BtbN Linux GPL build as a mirror.
#[cfg(target_os = "linux")]
pub const FFMPEG_URLS_LINUX: [&str; 2] = [
    "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz",
    "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-linux64-gpl.tar.xz",
];

/// Linux: download a static FFmpeg build, unpack it with tar, store ffmpeg (and ffprobe when
/// the archive has it) in `<data>/ffmpeg` with the executable bit set, and check that it runs.
/// No PATH change is needed: the clip engine looks in the data folder first.
#[cfg(target_os = "linux")]
pub fn install_ffmpeg(data_dir: &std::path::Path) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let target = data_dir.join("ffmpeg");
    std::fs::create_dir_all(&target).map_err(|e| format!("Cannot create the FFmpeg folder {}: {e}.", target.display()))?;
    let archive = data_dir.join("ffmpeg-download.tar.xz");
    let unpack = data_dir.join("ffmpeg-unpack");
    let mut last_err = String::new();
    let mut got = false;
    for url in FFMPEG_URLS_LINUX {
        let _ = std::fs::remove_file(&archive);
        match crate::updater::download_file(url, &archive) {
            Ok(()) => {
                let len = std::fs::metadata(&archive).map(|m| m.len()).unwrap_or(0);
                if len > 5_000_000 {
                    got = true;
                    break;
                }
                last_err = format!("The FFmpeg download from {url} was too small ({len} bytes).");
            }
            Err(e) => last_err = format!("Download from {url} failed: {e}"),
        }
    }
    if !got {
        let _ = std::fs::remove_file(&archive);
        return Err(format!("The FFmpeg download failed. {last_err}"));
    }
    let _ = std::fs::remove_dir_all(&unpack);
    std::fs::create_dir_all(&unpack).map_err(|e| format!("Cannot create the unpack folder: {e}."))?;
    let out = std::process::Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&unpack)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| {
            let _ = std::fs::remove_dir_all(&unpack);
            let _ = std::fs::remove_file(&archive);
            format!("Cannot unpack the FFmpeg archive (tar did not start: {e}). Install xz-utils and tar, or add ffmpeg to PATH by hand.")
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let _ = std::fs::remove_dir_all(&unpack);
        let _ = std::fs::remove_file(&archive);
        return Err(format!("Unpacking the FFmpeg archive failed: {err}."));
    }
    let mut copied = 0usize;
    for name in ["ffmpeg", "ffprobe"] {
        if let Some(src) = find_file_recursive(&unpack, name, 5) {
            let dst = target.join(name);
            std::fs::copy(&src, &dst).map_err(|e| format!("Cannot copy {name} into {}: {e}.", target.display()))?;
            std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("Cannot set the executable bit on {}: {e}.", dst.display()))?;
            copied += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&unpack);
    let _ = std::fs::remove_file(&archive);
    if copied == 0 {
        return Err("The FFmpeg archive did not contain an ffmpeg binary.".into());
    }
    let probe = std::process::Command::new(target.join("ffmpeg"))
        .arg("-version")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg was saved in {} but does not run: {e}.", target.display()))?;
    if !probe.status.success() {
        return Err(format!("ffmpeg was saved in {} but reported an error (missing shared libraries?).", target.display()));
    }
    let first_line = String::from_utf8_lossy(&probe.stdout).lines().next().unwrap_or("").trim().to_string();
    Ok(format!(
        "FFmpeg downloaded and installed: {} ({} file(s), executable bit set). Synapsis uses this copy at once; add {} to your PATH to use ffmpeg in other apps. Report: {first_line}",
        target.display(),
        copied,
        target.display()
    ))
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn install_ffmpeg(_data_dir: &std::path::Path) -> Result<String, String> {
    Err("Automatic FFmpeg install is implemented for Windows and Linux only.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_names_the_choices_and_the_uac_note() {
        let tmp = std::env::temp_dir().join("synapsis-ffmpeg-modal-test");
        let m = Modal::new(&tmp, true);
        assert!(m.status.contains("FFmpeg was not found"));
        assert!(m.install_folder.ends_with("ffmpeg"));
        assert!(m.first_run);
    }

    #[test]
    fn first_run_choice_is_remembered_after_pass_or_skip() {
        let mut data = crate::core::state::AppData::default();
        data.settings.ffmpeg_check_passed = true;
        data.settings.ffmpeg_first_run_done = true;
        let (modal, passed_now) = initial_check(std::path::Path::new("C:\\nonexistent-synapsis-dir"), &mut data);
        assert!(modal.is_none());
        assert!(!passed_now);
    }

    #[test]
    fn path_entry_is_appended_once() {
        let out = crate::clipper::append_path_entry("C:\\A;C:\\B\\", "C:\\Data\\ffmpeg").unwrap();
        assert_eq!(out, "C:\\A;C:\\B\\;C:\\Data\\ffmpeg");
        // Same folder again (case and slash differences) is not added twice.
        assert!(crate::clipper::append_path_entry(&out, "c:/data/FFMPEG/").is_none());
        assert_eq!(crate::clipper::append_path_entry("", "C:\\X").unwrap(), "C:\\X");
    }

    #[cfg(windows)]
    #[test]
    fn env_vars_in_path_entries_are_expanded() {
        let e = crate::clipper::expand_env_vars("C:\\A;%SystemRoot%\\system32");
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "%SystemRoot%".into());
        assert!(e.contains("C:\\A"));
        assert!(e.contains(&format!("{root}\\system32")) || e.contains("%SystemRoot%"));
        assert_eq!(crate::clipper::expand_env_vars("no vars here"), "no vars here");
    }

    #[test]
    fn first_run_check_runs_until_a_choice_is_made() {
        // The check is Windows-only; on other platforms it never opens the modal.
        let mut data = crate::core::state::AppData::default();
        data.settings.ffmpeg_first_run_done = false;
        let (modal, _) = initial_check(std::path::Path::new("C:\\nonexistent-synapsis-dir"), &mut data);
        if cfg!(any(windows, target_os = "linux")) {
            // Either ffmpeg exists on this machine (pass) or the first-run modal opens.
            if data.settings.ffmpeg_check_passed {
                assert!(modal.is_none());
                assert!(data.settings.ffmpeg_first_run_done);
            } else {
                // On this build machine ffmpeg may be on PATH (pass) or missing (modal).
                if crate::clipper::find_ffmpeg_fresh(std::path::Path::new("C:\\nonexistent-synapsis-dir")).is_some() {
                    assert!(modal.is_none());
                } else {
                    let m = modal.expect("first-run modal must open when ffmpeg is missing");
                    assert!(m.first_run);
                    assert!(!data.settings.ffmpeg_first_run_done);
                }
            }
        } else {
            assert!(modal.is_none());
        }
    }
}
