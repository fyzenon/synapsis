//! Synapsis entry point: CLI helpers (--help, --version, --self-check, --scan)
//! and the guarded desktop UI.

// Release builds are Windows GUI programs: a normal launch opens only the app window, with no
// console window. Command-line runs attach to the parent terminal in `console::prepare`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod console;
mod single_instance;

use std::path::PathBuf;
use std::process::ExitCode;

use synapsis::core::catalog;
use synapsis::core::model::*;
use synapsis::core::state::{
    clamp_window_state, data_dir_from_args, export_profile, import_profile, load_window_state, AppData, Store, WindowState,
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use synapsis::driver::protocol::*;
use synapsis::driver::{self, DriverEngine, LogLevel};

const HELP: &str = "\
Synapsis - clean-room Razer control studio (Synapsis + Chroma workflows)

USAGE:
    synapsis [OPTIONS]

OPTIONS:
    --help               Show this help and exit
    --version            Print the version and exit
    --update-check       Check GitHub for a newer fyzenon/synapsis release and
                         print the result. Downloads and installs nothing.
    --self-check         Run headless checks in a temporary data folder.
                         No hardware handles and no audio endpoints are opened.
    --scan               Read-only HID enumeration (SetupAPI) and process
                         snapshot. No device handle is opened.
    --data-dir <PATH>    Use PATH for Synapsis state instead of the default
                         (SYNAPSIS_DATA_DIR, else %APPDATA%/Synapsis).
    --page <NAME>        Start the GUI on a page: dashboard, devices, effects,
                         studio, performance, macros, linked, profiles, connect,
                         driver-lab or settings.
    --startup            Used only by the Windows startup entry (HKCU Run). With
                         Settings > Start hidden in the tray ON, the window stays in the
                         tray; with it OFF, the window is shown. Without --startup every
                         launch, including double-clicking synapsis.exe, shows the window.
    --hidden             Check override: start with only the tray icon (window hidden)
                         for this one launch.
    --update-install     Download and verify the latest release, then start the restart
                         helper (same path as Settings > Check For Updates).

CHECKS (not features; see README section Checks):
    --watch-check        Headless check of the live hotplug watch: starts the HID
                         device watcher, sends synthetic WM_DEVICECHANGE arrival
                         and removal events to its window and confirms receipt.
                         No device handle is opened.
    --inject-device-event <arrive|remove>
                         Send a synthetic WM_DEVICECHANGE event to the device-watch
                         window of a running Synapsis. Used with SYNAPSIS_HID_SNAPSHOT
                         to prove attach/detach refresh without unplugging hardware.
    --hid-snapshot-capture <PATH>
                         Write the current read-only HID enumeration (with report
                         caps) to PATH as JSON for the snapshot check hook.
    --probe-devices      Read-only GET probe of each connected Razer device
                         (lighting, brightness, chroma, audio, mic, THX, EQ)
                         and print one report block per device.
    --handle-loop-check  Open and close the real wired Kraken device path 300
                         times in live mode, pushing Static each time. Fails on
                         any push error or process handle leak (prints before
                         and after handle counts).
    --inject-dongle-link <linked|unlinked|real>
                         Check hook: write or clear the dongle link override file
                         in the data folder so the running app sees GET 0x20
                         change without a second headset. Leave it cleared in
                         normal use.

ENVIRONMENT:
    SYNAPSIS_RENDERER    wgpu (default on Windows: Vulkan in this build; Direct3D 12
                         when that wgpu backend is compiled in) or glow (OpenGL).
                         The other renderer is used as fallback when the first one
                         cannot start.
    SYNAPSIS_STREAM_FAIL_FRAME=<n> (check only) Make the next write of live stream
                         frame #n fail once with a transport error, to prove stream
                         failure recovery without unplugging hardware. The hook is
                         consumed after it fires; leave it unset for normal use.
    SYNAPSIS_HID_SNAPSHOT (check only) Path to a JSON HID snapshot file. When set,
                         HID scans read the file instead of SetupAPI, so attach and
                         detach can be exercised on a machine whose devices cannot
                         be unplugged. Leave it unset in normal use.

SAFETY:
    Live mode is the normal mode for detected Razer hardware. Device scans are
    read-only. Optional switches in Settings can pause writes during games or
    block audio-category HID writes. Synapsis never modifies or closes Razer
    drivers or apps and never opens audio streams. Kraken V4 base-model volume
    and mute use Windows audio endpoints only from Devices > Audio (Apply to
    headset or Read Windows levels), and only when no linked game, known Call of
    Duty process, or fullscreen foreground app is detected and Audio Guard is off.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Resolve the data folder first so stdout/stderr can be routed to synapsis.log. This must
    // run before any printing: a normal launch (no arguments) never attaches a console and
    // sends stdout/stderr to synapsis.log only when the Debug log switch is on (otherwise to
    // NUL, so no log file is created); a launch with arguments attaches to the parent terminal
    // console so checks print there.
    let data_dir = data_dir_from_args(&args);
    let debug_log = synapsis::core::state::debug_log_enabled_in(&data_dir);
    console::prepare(&args, &data_dir.join("synapsis.log"), debug_log);
    if args.iter().any(|a| a == "--clip-test") {
        let code = synapsis::clipper::clip_test_cli(&args);
        return ExitCode::from(code as u8);
    }
    let mut start_page: Option<String> = None;
    let mut start_hidden = false;
    let mut startup_launch = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" => {
                println!("synapsis {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--data-dir" => {
                if args.get(i + 1).is_some() {
                    i += 1; // Value was already applied by data_dir_from_args.
                } else {
                    eprintln!("--data-dir needs a path.");
                    return ExitCode::from(2);
                }
            }
            "--page" => {
                if let Some(p) = args.get(i + 1) {
                    start_page = Some(p.clone());
                    i += 1;
                } else {
                    eprintln!("--page needs a page name.");
                    return ExitCode::from(2);
                }
            }
            "--hidden" => {
                start_hidden = true;
            }
            "--startup" => {
                startup_launch = true;
            }
            "--update-install" => {
                return match synapsis::updater::cli_install() {
                    Ok(msg) => {
                        println!("{msg}");
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("Update install failed: {err}");
                        ExitCode::from(1)
                    }
                };
            }
            "--update-check" => {
                return match synapsis::updater::cli_check() {
                    Ok(msg) => {
                        println!("{msg}");
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("Update check failed: {err}");
                        ExitCode::from(1)
                    }
                };
            }
            "--self-check" => {
                return if self_check() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            "--scan" => {
                return if scan_read_only() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            "--watch-check" => {
                return if hotplug_watch_check() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            "--inject-device-event" => {
                let arg = args.get(i + 1).cloned().unwrap_or_default();
                let event = match arg.to_ascii_lowercase().as_str() {
                    "arrive" | "arrival" | "attach" => driver::platform::DeviceEvent::Arrival,
                    "remove" | "removal" | "detach" => driver::platform::DeviceEvent::Removal,
                    _ => {
                        eprintln!("--inject-device-event needs 'arrive' or 'remove'.");
                        return ExitCode::from(2);
                    }
                };
                return match driver::platform::inject_device_event(event) {
                    Ok(()) => {
                        println!(
                            "Synthetic WM_DEVICECHANGE {} event delivered to the running Synapsis device-watch window.",
                            arg
                        );
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("{err}");
                        ExitCode::from(1)
                    }
                };
            }
            "--hid-snapshot-capture" => {
                let Some(path) = args.get(i + 1) else {
                    eprintln!("--hid-snapshot-capture needs a path.");
                    return ExitCode::from(2);
                };
                return if capture_hid_snapshot(PathBuf::from(path)) {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                };
            }
            "--probe-devices" => {
                return if probe_devices() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            "--handle-loop-check" => {
                return if handle_loop_check() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            }
            "--inject-dongle-link" => {
                let arg = args.get(i + 1).cloned().unwrap_or_default().to_ascii_lowercase();
                let file = data_dir.join("dongle-link-hook.txt");
                let res = match arg.as_str() {
                    "linked" => std::fs::write(&file, "linked\n").map(|_| format!("Dongle link hook set to linked (file {}).", file.display())).map_err(|e| e.to_string()),
                    "unlinked" | "notlinked" => std::fs::write(&file, "unlinked\n").map(|_| format!("Dongle link hook set to unlinked (file {}).", file.display())).map_err(|e| e.to_string()),
                    "real" | "clear" | "none" => match std::fs::remove_file(&file) {
                        Ok(()) => Ok(format!("Dongle link hook cleared ({} removed).", file.display())),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("Dongle link hook was already cleared.".to_string()),
                        Err(e) => Err(e.to_string()),
                    },
                    _ => {
                        eprintln!("--inject-dongle-link needs 'linked', 'unlinked' or 'real'.");
                        return ExitCode::from(2);
                    }
                };
                return match res {
                    Ok(msg) => {
                        println!("{msg}");
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("Dongle link hook failed: {err}");
                        ExitCode::from(1)
                    }
                };
            }
            other => {
                eprintln!("Unknown option: {other}\nRun synapsis --help for usage.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    if let Some(page) = start_page {
        std::env::set_var("SYNAPSIS_START_PAGE", page);
    }
    // Hidden start applies only to the Windows startup entry (--startup) when the saved
    // "Start hidden in the tray" setting is ON. A normal launch (double-click, shortcut or
    // `synapsis.exe` with no arguments) always shows the window. --hidden is a check override.
    let explicit_page = args.iter().any(|a| a == "--page");
    let launch_note: String;
    if start_hidden {
        launch_note = "explicit --hidden launch: window starts hidden in the tray".into();
    } else if startup_launch && !explicit_page {
        let saved = Store::new(data_dir.clone()).load();
        if saved.settings.start_hidden_in_tray {
            start_hidden = true;
            launch_note = "Windows startup (--startup) with Start hidden in the tray ON: window starts hidden in the tray".into();
        } else {
            launch_note = "Windows startup (--startup) with Start hidden in the tray OFF: window is shown on screen".into();
        }
    } else if startup_launch && explicit_page {
        launch_note = "--startup with an explicit --page: window is shown on screen".into();
    } else {
        launch_note = "normal launch (no --startup): window is shown on screen even when Start hidden in the tray is ON".into();
    }
    std::env::set_var("SYNAPSIS_LAUNCH_NOTE", &launch_note);
    if start_hidden {
        std::env::set_var("SYNAPSIS_START_HIDDEN", "1");
    } else {
        std::env::remove_var("SYNAPSIS_START_HIDDEN");
    }
    // One GUI instance per Windows session: a second launch raises the first window and exits
    // without creating a second window or a second HID session. If the first instance exits
    // while the second launch waits, that launch takes over and starts normally. CLI flags
    // returned above.
    match single_instance::acquire() {
        single_instance::Launch::Primary => {}
        single_instance::Launch::Existing { asked } => {
            let line = if asked {
                format!(
                    "Second launch (pid {}) detected the running Synapsis instance and asked it to open its window; no second window, tray icon or HID session was opened.\n",
                    std::process::id()
                )
            } else {
                format!(
                    "Second launch (pid {}) detected the running Synapsis instance but it did not take the open request; no second window, tray icon or HID session was opened.\n",
                    std::process::id()
                )
            };
            if debug_log {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir.join("synapsis.log")) {
                    let _ = f.write_all(line.as_bytes());
                }
            }
            if asked {
                eprintln!("Synapsis is already running. Its window was opened; no second instance was started.");
            } else {
                eprintln!("Synapsis is already running and did not take the open request; no second instance was started.");
            }
            return ExitCode::SUCCESS;
        }
    }
    // Linux: the read-only evdev monitor starts on every GUI launch, so global shortcuts,
    // clip hotkeys, macro triggers and Color On all see key and button state even while both
    // Color On switches are off. It never grabs or injects input.
    #[cfg(target_os = "linux")]
    driver::platform::start_input_monitor();
    match run_gui(data_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Synapsis could not start the window: {err}");
            ExitCode::from(1)
        }
    }
}

/// Pick the best graphics adapter that can present to the window. Hardware adapters always win
/// over software adapters (the adapter type is the top score term); among adapters of the same
/// type, Direct3D 12 or Vulkan wins over OpenGL. This keeps the window away from a disabled
/// integrated GPU, a software rasterizer or a broken OpenGL driver that presents a blank white window.
fn select_wgpu_adapter(
    adapters: &[eframe::wgpu::Adapter],
    surface: Option<&eframe::wgpu::Surface<'_>>,
) -> Result<eframe::wgpu::Adapter, String> {
    use eframe::wgpu::{Adapter, Backend, DeviceType};
    fn backend_score(backend: Backend) -> u32 {
        match backend {
            Backend::Dx12 => 5,
            Backend::Vulkan => 4,
            Backend::Metal => 3,
            Backend::Gl => 1,
            _ => 0,
        }
    }
    fn device_score(kind: DeviceType) -> u32 {
        match kind {
            DeviceType::DiscreteGpu => 5,
            DeviceType::IntegratedGpu => 4,
            DeviceType::VirtualGpu => 3,
            DeviceType::Other => 2,
            DeviceType::Cpu => 1,
        }
    }
    let mut best: Option<(u32, &Adapter)> = None;
    for adapter in adapters {
        if let Some(surface) = surface {
            if !adapter.is_surface_supported(surface) {
                continue;
            }
        }
        let info = adapter.get_info();
        let score = device_score(info.device_type) * 100 + backend_score(info.backend) * 10;
        if best.map_or(true, |(best_score, _)| score > best_score) {
            best = Some((score, adapter));
        }
    }
    best.map(|(_, adapter)| adapter.clone())
        .ok_or_else(|| "No graphics adapter can draw to this window.".to_string())
}

fn wgpu_configuration() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::wgpu;
    let mut config = eframe::egui_wgpu::WgpuConfiguration::default();
    // Strict vsync: every finished frame is presented at a vertical blank. AutoVsync may pick
    // FifoRelaxed, which tears and can show a late frame mid-scanout on this AMD GPU.
    config.present_mode = wgpu::PresentMode::Fifo;
    config.desired_maximum_frame_latency = Some(2);
    config.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(eframe::egui_wgpu::WgpuSetupCreateNew {
        instance_descriptor: wgpu::InstanceDescriptor {
            // Direct3D 12 first, Vulkan second (both PRIMARY backends; the dx12 feature is
            // enabled in Cargo.toml). The adapter chooser below prefers Direct3D 12. wgpu never
            // uses the OpenGL path, which can stay blank white on some AMD and hybrid GPU
            // setups. If no such adapter exists, the app falls back to the OpenGL (glow) renderer.
            backends: wgpu::Backends::PRIMARY,
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        },
        power_preference: wgpu::PowerPreference::HighPerformance,
        native_adapter_selector: Some(std::sync::Arc::new(select_wgpu_adapter)),
        ..Default::default()
    });
    config
}

/// Saved window size and position, clamped to the visible desktop so a window can never come
/// back off screen. None on a first run or when no valid window.json exists.
fn saved_window_geometry(data_dir: &std::path::Path) -> Option<WindowState> {
    let saved = load_window_state(data_dir)?;
    let (ox, oy, sw, sh) = desktop_bounds();
    Some(clamp_window_state(&saved, ox, oy, sw, sh))
}

#[cfg(windows)]
fn desktop_bounds() -> (f32, f32, f32, f32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if w > 0 && h > 0 {
            (x as f32, y as f32, w as f32, h as f32)
        } else {
            (0.0, 0.0, 1920.0, 1080.0)
        }
    }
}

#[cfg(not(windows))]
fn desktop_bounds() -> (f32, f32, f32, f32) {
    (0.0, 0.0, 1920.0, 1080.0)
}

fn native_options(renderer: eframe::Renderer, window: Option<WindowState>) -> eframe::NativeOptions {
    // The window gets its saved size and on-screen position in every launch. eframe creates the
    // window hidden and shows it after the first painted frame. A --startup hidden launch cloaks
    // the window with the Desktop Window Manager (DWMWA_CLOAK) in its first update, in the same
    // event loop pass as that first-frame show, so it is never drawn on screen. The window is
    // never created off screen and never minimized to hide: an off-screen window can be moved
    // by Windows to the screen corner, and a minimized window without a taskbar button leaves a
    // small title-bar frame at the bottom-left corner above the taskbar.
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_min_inner_size([MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT])
        .with_title("Synapsis")
        .with_app_id("synapsis")
        .with_visible(true);
    let viewport = match window {
        Some(ws) => viewport
            .with_inner_size([ws.width, ws.height])
            .with_position([ws.x, ws.y])
            .with_maximized(ws.maximized),
        None => viewport.with_inner_size([DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT]),
    };
    let mut options = eframe::NativeOptions {
        renderer,
        viewport,
        ..Default::default()
    };
    options.wgpu_options = wgpu_configuration();
    options
}

fn renderer_label(renderer: eframe::Renderer) -> &'static str {
    match renderer {
        eframe::Renderer::Glow => "OpenGL",
        eframe::Renderer::Wgpu => "Direct3D/Vulkan",
    }
}

/// Start the GUI. On Windows the wgpu renderer (Direct3D 12 or Vulkan) is tried first and the
/// OpenGL renderer is the fallback. If the first renderer cannot start, the other one is tried
/// in the same process. Set SYNAPSIS_RENDERER=glow or SYNAPSIS_RENDERER=wgpu to choose first.
fn run_gui(data_dir: PathBuf) -> Result<(), String> {
    // Round 21: every panic is written to synapsis.log by the hook when the Debug log switch is
    // on, and the guarded steps (clip engine, Chroma Connect bridge, HID stream/hotplug, helper
    // threads) recover from it. With Debug log off the hook writes no file.
    let crash_log = if synapsis::core::state::debug_log_enabled_in(&data_dir) {
        Some(data_dir.join("synapsis.log"))
    } else {
        None
    };
    synapsis::crash::install_hook(crash_log);
    let forced = std::env::var("SYNAPSIS_RENDERER").unwrap_or_default().to_ascii_lowercase();
    let order: Vec<eframe::Renderer> = match forced.as_str() {
        "glow" | "opengl" | "gl" => vec![eframe::Renderer::Glow, eframe::Renderer::Wgpu],
        "wgpu" | "dx12" | "vulkan" => vec![eframe::Renderer::Wgpu, eframe::Renderer::Glow],
        _ => {
            #[cfg(target_os = "windows")]
            {
                vec![eframe::Renderer::Wgpu, eframe::Renderer::Glow]
            }
            #[cfg(not(target_os = "windows"))]
            {
                vec![eframe::Renderer::Glow, eframe::Renderer::Wgpu]
            }
        }
    };
    let mut errors: Vec<String> = Vec::new();
    let window = saved_window_geometry(&data_dir);
    for renderer in order {
        let dir = data_dir.clone();
        let result = eframe::run_native(
            "Synapsis",
            native_options(renderer, window),
            Box::new(move |cc| Ok(Box::new(synapsis::app::SynapsisApp::new(cc, dir, window)))),
        );
        match result {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!(
                    "Synapsis: the {} renderer could not start ({err}); trying the next renderer.",
                    renderer_label(renderer)
                );
                errors.push(format!("{} renderer: {err}", renderer_label(renderer)));
            }
        }
    }
    Err(errors.join("; "))
}

fn scan_read_only() -> bool {
    println!("Synapsis {} - read-only scan", env!("CARGO_PKG_VERSION"));
    let mut scan_ok = true;
    match driver::platform::scan_hid_interfaces() {
        Ok(list) => {
            let razer: Vec<_> = list.iter().filter(|i| i.vendor_id == 0x1532).collect();
            println!("HID interfaces total: {} (Razer: {})", list.len(), razer.len());
            let mut seen_pids: Vec<u16> = Vec::new();
            for iface in &razer {
                if !seen_pids.contains(&iface.product_id) {
                    seen_pids.push(iface.product_id);
                }
            }
            for pid in &seen_pids {
                let count = razer.iter().filter(|i| i.product_id == *pid).count();
                let name = catalog::spec_for_pid(*pid)
                    .map(|s| s.name)
                    .unwrap_or_else(|| "Unknown Razer HID (generic device will be created)".to_string());
                println!("  PID 0x{pid:04X}  {name}  [{count} HID path(s)]");
            }
            println!("No device handles were opened. No audio endpoints were touched.");
        }
        Err(err) => {
            println!("HID scan unavailable: {err}");
            scan_ok = false;
        }
    }
    let procs_raw = driver::platform::list_processes();
    let procs: Vec<String> = procs_raw.iter().map(|p| p.name.to_ascii_lowercase()).collect();
    let synapse: Vec<&str> = driver::SYNAPSE_PROCESS_NAMES
        .iter()
        .copied()
        .filter(|n| procs.iter().any(|p| p == n))
        .collect();
    if synapse.is_empty() {
        println!("Razer Synapse processes: none detected");
    } else {
        println!("Razer Synapse processes detected (Synapsis writes still work): {}", synapse.join(", "));
    }
    let data = AppData::default();
    let games = synapsis::core::state::game_process_names(&data.linked_games);
    let running_games: Vec<&str> = games.iter().filter(|g| procs.iter().any(|p| p.eq_ignore_ascii_case(g))).map(|s| s.as_str()).collect();
    if !running_games.is_empty() {
        println!("Linked or known game processes detected: {}", running_games.join(", "));
    }
    let fullscreen = driver::platform::foreground_fullscreen_process(&procs_raw)
        .filter(|name| !driver::is_ignored_fullscreen_process(name));
    match &fullscreen {
        Some(name) => println!(
            "Foreground fullscreen app detected: {} (treated as a running game: audio endpoints stay closed; pause-in-games applies when ON)",
            name.to_ascii_lowercase()
        ),
        None => println!("Foreground fullscreen app: none detected"),
    }
    if running_games.is_empty() && fullscreen.is_none() {
        println!("Game detection: no game or fullscreen app detected");
    }
    scan_ok
}

/// Check hook (not a feature): write the read-only HID enumeration, including report caps
/// read through zero-access metadata handles, to a JSON file for SYNAPSIS_HID_SNAPSHOT.
fn capture_hid_snapshot(path: PathBuf) -> bool {
    if std::env::var("SYNAPSIS_HID_SNAPSHOT").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        eprintln!("SYNAPSIS_HID_SNAPSHOT is set. Clear it before capturing a snapshot of the real HID interfaces.");
        return false;
    }
    match driver::platform::scan_hid_interfaces() {
        Ok(mut list) => {
            for iface in &mut list {
                if let Some(caps) = driver::platform::hid_caps(&iface.device_path) {
                    iface.usage_page = caps.usage_page;
                    iface.usage = caps.usage;
                    iface.input_report_len = caps.input_report_len;
                    iface.output_report_len = caps.output_report_len;
                    iface.feature_report_len = caps.feature_report_len;
                }
            }
            let razer = list.iter().filter(|i| i.vendor_id == 0x1532).count();
            let json = match serde_json::to_string_pretty(&list) {
                Ok(j) => j,
                Err(e) => {
                    eprintln!("Snapshot encode failed: {e}");
                    return false;
                }
            };
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            match std::fs::write(&path, json) {
                Ok(()) => {
                    println!(
                        "HID snapshot written to {} ({} interfaces, {} Razer). Read-only scan; no report was read or written and no audio endpoint was opened.",
                        path.display(),
                        list.len(),
                        razer
                    );
                    true
                }
                Err(e) => {
                    eprintln!("Could not write snapshot: {e}");
                    false
                }
            }
        }
        Err(err) => {
            eprintln!("HID scan failed: {err}");
            false
        }
    }
}

/// Read-only probe of each connected Razer device. Prints one block per PID with the answers
/// from the safe GET command set and the THX container from Windows audio endpoints only
/// (no THX DLL load, no capture binding, no microphone access).
fn probe_devices() -> bool {
    println!("Synapsis {} - connected Razer device probe (read-only GET commands)", env!("CARGO_PKG_VERSION"));
    if !driver::platform::live_transport_supported() {
        println!("Live HID transport is not available on this OS.");
        return false;
    }
    let mut scan_engine = DriverEngine::new();
    scan_engine.rescan_interfaces();
    scan_engine.describe_interfaces();
    let ifaces = scan_engine.interfaces.clone();
    let mut pids: Vec<u16> = ifaces.iter().filter(|i| i.vendor_id == 0x1532 && i.product_id != 0).map(|i| i.product_id).collect();
    pids.sort_unstable();
    pids.dedup();
    if pids.is_empty() {
        println!("No connected Razer devices found.");
        return true;
    }
    for pid in pids {
        let matching: Vec<_> = ifaces.iter().filter(|i| i.vendor_id == 0x1532 && i.product_id == pid).cloned().collect();
        let best = matching
            .iter()
            .max_by_key(|i| {
                if i.usage_page == driver::protocol::K64_VENDOR_USAGE_PAGE && i.usage == driver::protocol::K64_VENDOR_USAGE { 3 }
                else if i.feature_report_len >= 90 { 2 }
                else if i.feature_report_len > 0 { 1 }
                else { 0 }
            })
            .cloned();
        let Some(iface) = best else { continue };
        let spec = match catalog::spec_for_pid(pid) {
            Some(s) => s,
            None => {
                let mut s = catalog::generic_spec(pid, DeviceCategory::Other);
                if iface.product.trim().to_ascii_lowercase().starts_with("razer") {
                    s.name = iface.product.trim().to_string();
                }
                s.catalog_source = "Unknown Razer HID - generic controls".into();
                s
            }
        };
        let probe = driver::probe_device_readonly(&iface, &spec, 0x10);
        println!("=== Device: {} 0x{:04X} ===", spec.name, pid);
        println!("Interface: {} (usage 0x{:04X}:0x{:04X}, feature {} bytes)", iface.device_path, iface.usage_page, iface.usage, iface.feature_report_len);
        println!("Protocol: {}", probe.protocol);
        for a in &probe.answers {
            match (&a.data, &a.error) {
                (Some(d), _) => println!("  [ANSWER] {} (cmd 0x{:02X}): {}", a.label, a.command, d.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
                (None, Some(e)) => println!("  [NO ANSWER] {} (cmd 0x{:02X}): {e}", a.label, a.command),
                _ => {}
            }
        }
        println!("  Lighting/chroma answered: {} (chroma {:?}, brightness {:?})", probe.lighting_answered, probe.chroma, probe.brightness);
        println!("  Audio answers: {} | Mic answers: {}", probe.audio_answered, probe.mic_answered);
        match (&probe.thx_container, &probe.thx_error) {
            (Some(c), _) => println!("  THX container: {c}"),
            (None, Some(e)) => println!("  THX container: unavailable ({e})"),
            _ => {}
        }
        if let Some(reason) = &probe.stop_reason {
            println!("  Stop: {reason}");
        }
        println!("  Tabs from probe: {:?}", synapsis::app::visible_detail_tabs_with_probe(&spec, Some(&probe)));
        println!();
    }
    driver::thx::shutdown();
    true
}

/// Live handle-loop check: 300 opens/sends/closes of the real wired Kraken vendor collection.
fn handle_loop_check() -> bool {
    println!("Synapsis {} - live device handle loop check (300 opens/closes with a real push)", env!("CARGO_PKG_VERSION"));
    if !driver::platform::live_transport_supported() {
        println!("Live HID transport is not available on this OS.");
        return false;
    }
    let mut engine = DriverEngine::new();
    engine.rescan_interfaces();
    engine.describe_interfaces();
    let ifaces = engine.interfaces.clone();
    let wired = ifaces.iter().find(|i| {
        i.vendor_id == 0x1532
            && matches!(i.product_id, 0x056B | 0x0567 | 0x0587)
            && i.usage_page == driver::protocol::K64_VENDOR_USAGE_PAGE
            && i.usage == driver::protocol::K64_VENDOR_USAGE
    }).cloned();
    let Some(iface) = wired else {
        println!("FAIL: no wired Kraken V4 vendor collection found; connect a wired headset and run again.");
        return false;
    };
    let spec = match catalog::spec_for_pid(iface.product_id) {
        Some(s) => s,
        None => {
            println!("FAIL: no catalog spec for PID 0x{:04X}.", iface.product_id);
            return false;
        }
    };
    let mut data = AppData::default();
    let key = format!("det-{:04X}", spec.pid);
    let settings = data.settings_for_device(&key, &spec).clone();
    let before = driver::platform::process_handle_count();
    let mut ok = 0usize;
    let mut failures = 0usize;
    let mut first_err: Option<String> = None;
    let iterations = 300usize;
    for i in 0..iterations {
        engine.k64_reset_session();
        match engine.apply_lighting(&spec, &settings, Some(&iface), &data) {
            Ok(_) => ok += 1,
            Err(e) => {
                failures += 1;
                if first_err.is_none() { first_err = Some(format!("iteration {}: {e}", i + 1)); }
            }
        }
        engine.k64_reset_session();
    }
    engine.k64_reset_session();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let after = driver::platform::process_handle_count();
    let delta = match (before, after) { (Some(b), Some(a)) => Some(a as i64 - b as i64), _ => None };
    println!("Device: {} 0x{:04X} ({})", spec.name, spec.pid, iface.device_path);
    println!("Iterations: {iterations}; pushes passed: {ok}; push failures: {failures}");
    if let Some(e) = &first_err { println!("First push error: {e}"); }
    println!("Process handles before: {}; after: {}; delta: {}", before.map(|v| v.to_string()).unwrap_or_else(|| "n/a".into()), after.map(|v| v.to_string()).unwrap_or_else(|| "n/a".into()), delta.map(|v| v.to_string()).unwrap_or_else(|| "n/a".into()));
    let leaked = delta.map(|d| d > 0).unwrap_or(true);
    println!("{}", if failures == 0 && !leaked { "PASS: no push failure and no handle leak." } else if failures > 0 { "FAIL: a push threw." } else { "FAIL: handle count grew (handle leak)." });
    failures == 0 && !leaked
}

/// Check hook (not a feature): prove the hotplug watch path without unplugging hardware.
/// Starts the same HID device watcher the GUI uses, sends synthetic WM_DEVICECHANGE
/// arrival and removal events to its window and confirms the watcher receives both.
fn hotplug_watch_check() -> bool {
    println!(
        "Synapsis {} - hotplug watch check (synthetic WM_DEVICECHANGE events delivered to the HID device-watch window)",
        env!("CARGO_PKG_VERSION")
    );
    let watcher = driver::platform::DeviceWatcher::start();
    let mut results: Vec<(bool, String)> = Vec::new();
    let armed = watcher.is_armed();
    let detail = watcher.error().map(|e| format!(" ({e})")).unwrap_or_default();
    check(
        &mut results,
        armed,
        format!("HID device-watch window is armed for device-interface notifications{detail}"),
    );
    if armed {
        for (label, event, code) in [
            ("arrival", driver::platform::DeviceEvent::Arrival, "DBT_DEVICEARRIVAL"),
            ("removal", driver::platform::DeviceEvent::Removal, "DBT_DEVICEREMOVECOMPLETE"),
        ] {
            let _ = watcher.take_change();
            let delivered = driver::platform::inject_device_event(event);
            let mut seen = false;
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_millis(1500) {
                if watcher.take_change() {
                    seen = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let ok = delivered.is_ok() && seen;
            let text = match delivered {
                Ok(()) if seen => format!("synthetic {label} event ({code}) was received by the watcher window"),
                Ok(()) => format!("synthetic {label} event ({code}) was delivered but the watcher did not record it"),
                Err(err) => format!("synthetic {label} event ({code}) failed: {err}"),
            };
            check(&mut results, ok, text);
        }
    }
    drop(watcher);
    let failed = results.iter().filter(|(ok, _)| !ok).count();
    for (ok, text) in &results {
        println!("  [{}] {text}", if *ok { "PASS" } else { "FAIL" });
    }
    println!("{} passed, {} failed", results.len() - failed, failed);
    failed == 0
}

fn check(results: &mut Vec<(bool, String)>, ok: bool, text: impl Into<String>) {
    results.push((ok, text.into()));
}

fn self_check() -> bool {
    let mut results: Vec<(bool, String)> = Vec::new();
    let temp = std::env::temp_dir().join(format!("synapsis-selfcheck-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);

    // Round 21: internal panic guard (the app keeps running after a guarded crash).
    let _ = synapsis::crash::take_recoveries();
    let caught = synapsis::crash::guard("self-check step", || -> u32 { panic!("self-check injected panic") });
    let caught_ok = matches!(&caught, Err(m) if m.contains("self-check injected panic"));
    let bg = synapsis::crash::guard_background("self-check thread", 7u32, || -> u32 { panic!("self-check thread panic") });
    let recs = synapsis::crash::take_recoveries();
    let rec_ok = bg == 7 && recs.iter().any(|r| r.area == "self-check thread" && r.message.contains("self-check thread panic"));
    check(&mut results, caught_ok, "internal panic guard catches a panic in a guarded step and returns control (the app keeps running)");
    check(&mut results, rec_ok, "background thread panic is caught, queued as a recovery notice and the thread returns its fallback");

    // Catalog facts.
    let count = catalog::catalog_count();
    check(&mut results, count >= 280, format!("catalog loads {count} device models"));
    let kraken = catalog::spec_for_pid(0x056C);
    check(
        &mut results,
        kraken
            .as_ref()
            .map(|s| s.category == DeviceCategory::Headset && s.capabilities.lighting && s.capabilities.audio && s.capabilities.spatial_audio && s.mesh_zones() == 9)
            .unwrap_or(false),
        "Kraken V4 facts: Headset, 9-LED ring, lighting + THX spatial audio",
    );
    check(
        &mut results,
        kraken.as_ref().map(|s| !s.capabilities.haptics).unwrap_or(false),
        "Kraken V4 base model lists no Sensa HD haptics",
    );
    let huntsman = catalog::spec_for_pid(0x02A6);
    check(
        &mut results,
        huntsman.as_ref().map(|s| s.capabilities.analog && s.capabilities.rapid_trigger && s.capabilities.remap).unwrap_or(false),
        "Huntsman V3 Pro is analog with Rapid Trigger and remap",
    );
    check(
        &mut results,
        catalog::generic_spec(0xF00D, DeviceCategory::Other).pid == 0xF00D,
        "unknown Razer PID gets a generic device spec",
    );

    // Persistence roundtrip in a temporary data folder.
    let mut store = Store::new(temp.join("data"));
    let mut data = store.load();
    data.sanitize();
    check(
        &mut results,
        data.macros.is_empty() && EffectKind::all_studio().len() == 13,
        "first-run state seeds no macros and offers only the 13 real effects",
    );
    let key_spec = catalog::spec_for_pid(0x028D).unwrap_or_else(|| catalog::generic_spec(0x0001, DeviceCategory::Keyboard));
    {
        let s = data.settings_for_device("self-check-device", &key_spec);
        s.lighting.brightness = 42;
        s.performance.dpi_stages = vec![800, 1600, 3200];
    }
    let save_ok = store.save_now(&data).is_ok();
    let loaded = Store::new(temp.join("data")).load();
    let persisted = loaded
        .profiles
        .iter()
        .any(|p| p.device_settings.get("self-check-device").map(|s| s.lighting.brightness == 42).unwrap_or(false));
    check(&mut results, save_ok && persisted, "state saves and reloads from a temporary folder");
    let export_path = temp.join("profile.json");
    let export_ok = export_profile(&export_path, data.active_profile()).is_ok();
    let imported_ok = import_profile(&export_path).map(|p| p.name == data.active_profile().name).unwrap_or(false);
    check(&mut results, export_ok && imported_ok, "profile export/import roundtrip");

    // Protocol encoding and BLE framing.
    let report = RazerReport::request(0x1F, 0x0F, 0x02, &[0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 68, 240, 138]).unwrap();
    let bytes = report.to_bytes();
    check(&mut results, bytes.len() == 90 && report.crc_valid() && bytes[88] == bytes[2..88].iter().fold(0, |a, b| a ^ b), "90-byte report layout with CRC XOR over bytes 2..87");
    let resp = [0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x05, 0x04];
    let ble_ok = BleFrame::decode_response(&resp, 0x00).map(|f| decode_firmware_response(&f.payload) == Some((0, 0, 5, 4))).unwrap_or(false);
    check(&mut results, ble_ok, "BLE v3.0 V2 response decodes sample firmware payload");
    let frames = BleFrame::encode_v2(0x00, &[0u8; 40], 20).map(|f| f.len()).unwrap_or(0);
    check(&mut results, frames == 4, "BLE v3.0 V2 chunks oversized payloads with a repeated header");
    let k64_ok = k64_direct_frame(0, 0, &vec![[10u8, 20, 30]; 9])
        .map(|f| f[0] == 0x02 && f[6] == 32 && f[7] == 0x0F && f[8] == 0x03 && f[14] == 8 && f[15] == 10 && f[41] == 30)
        .unwrap_or(false)
        && k64_command_frame(1, 0x80, 0x2A)[62] == k64_checksum(&k64_command_frame(1, 0x80, 0x2A));
    check(&mut results, k64_ok, "Kraken V4 64-byte report-0x02 frame layout and checksum");
    let connect = k64_connect_frame(0, 0x00);
    let force = k64_force_chroma_frame(1, 0x00, true);
    let static_fx = k64_mode_frame(2, 0x00, 0x01);
    let host_ok = connect[6] == 0x04
        && &connect[10..13] == [0x02, 0x00, 0x00]
        && connect[62] == k64_checksum(&connect)
        && force[6] == 0x05
        && &force[10..14] == [0xE8, 0x00, 0x01, 0x01]
        && force[62] == k64_checksum(&force)
        && static_fx[6] == 0x05
        && &static_fx[10..14] == [0xC0, 0x00, 0x01, 0x01]
        && static_fx[62] == k64_checksum(&static_fx);
    check(
        &mut results,
        host_ok,
        "Kraken V4 lighting start-up frames: connect 0x02, Force Chroma 0xE8 0x01, static effect 0xC0 0x01",
    );
    let eq_bands: [i8; 10] = [2, 1, 0, -1, -2, -1, 0, 1, 2, 1];
    let val_frame = k64_accessory_value_frame(1, 0x00, K64_CMD_SET_EQ_PRESET, 0x01, K64_EQ_MUSIC);
    let eq_frame = k64_eq_frame(2, 0x00, &eq_bands);
    let mut set_reply = [0u8; 64];
    set_reply[0] = 0x02;
    set_reply[1] = 0x02;
    set_reply[2] = 0x61;
    set_reply[6] = 0x05;
    set_reply[8] = 0x80;
    set_reply[9] = 0x80;
    set_reply[10] = 0x93;
    set_reply[11] = 0x01;
    set_reply[12] = 0x01;
    set_reply[62] = 0xF5;
    let audio_frames = val_frame[10] == 0x93
        && val_frame[12] == 0x01
        && val_frame[13] == 0x08
        && eq_frame[6] == 0x0E
        && eq_frame[10] == 0x95
        && eq_frame[12] == 0x0A
        && eq_frame[13..23] == eq_bands.map(|b| b as u8)
        && k64_parse_set_reply(&set_reply, 1, 0x00, 0x93);
    check(&mut results, audio_frames, "Kraken V4 audio frames and status-0x02 reply parser");
    let balance_frame = k64_accessory_value_frame(3, 0x80, K64_CMD_SET_GAME_CHAT, 0x01, 10);
    let mute_frame = k64_accessory_value_frame(4, 0x00, K64_CMD_SET_MIC_MUTE, 0x01, 1);
    let bands_read = k64_decode_eq_bands(&[0x01, 0x02, 0x01, 0xFE, 0x00, 0x02, 0x03, 0x01, 0x01, 0xFF]);
    let audio_extra = &balance_frame[10..14] == [0xE4, 0x00, 0x01, 10]
        && balance_frame[9] == 0x80
        && &mute_frame[10..14] == [0xE9, 0x00, 0x01, 1]
        && bands_read == Some([1.0, 2.0, 1.0, -2.0, 0.0, 2.0, 3.0, 1.0, 1.0, -1.0])
        && K64_CMD_GET_GAME_CHAT == 0xE5
        && K64_CMD_GET_EQ_PRESET == 0x13
        && K64_CMD_GET_MIC_MUTE == 0x55
        && K64_CMD_GET_WIRELESS_TIMEOUT == 0x2C
        && K64_CMD_SET_WIRELESS_TIMEOUT == 0xAC
        && k64_decode_timeout_minutes(&[0x1E]) == Some(30)
        && k64_decode_timeout_minutes(&[0x2D]) == Some(45)
        && k64_decode_timeout_minutes(&[0x00]) == Some(0)
        && k64_decode_timeout_minutes(&[0x0A]) == None;
    let timeout_frame = k64_accessory_value_frame(2, 0x00, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, 30);
    let timeout_frame_dongle = k64_accessory_value_frame(3, 0x80, K64_CMD_SET_WIRELESS_TIMEOUT, 0x01, 0);
    let timeout_frames_ok = &timeout_frame[10..17] == [0xAC, 0x00, 0x01, 30, 0, 0, 0]
        && timeout_frame[9] == 0x00
        && timeout_frame[62] == k64_checksum(&timeout_frame)
        && &timeout_frame_dongle[10..17] == [0xAC, 0x00, 0x01, 0, 0, 0, 0]
        && timeout_frame_dongle[9] == 0x80
        && timeout_frame_dongle[62] == k64_checksum(&timeout_frame_dongle);
    check(&mut results, audio_extra && timeout_frames_ok, "Kraken V4 confirmed audio controls: game/chat 0xE5/0xE4, mic mute 0x55/0xE9, wireless timeout GET 0x2C / SET 0xAC (01 TO 00 00 00) frames, EQ band decode");
    let fw_eq_off = k64_speaker_eq_status_frame(1, 0x00, false);
    let fw_eq_on = k64_speaker_eq_status_frame(2, 0x80, true);
    let thx_ok = fw_eq_off[6] == 0x05
        && &fw_eq_off[10..14] == [0x9E, 0x00, 0x01, 0x00]
        && fw_eq_off[62] == k64_checksum(&fw_eq_off)
        && fw_eq_on[9] == 0x80
        && &fw_eq_on[10..14] == [0x9E, 0x00, 0x01, 0x01]
        && fw_eq_on[62] == k64_checksum(&fw_eq_on)
        && K64_CMD_GET_SPEAKER_EQ_STATUS == 0x1E
        && K64_CMD_SET_SPEAKER_EQ_STATUS == 0x9E
        && driver::thx::noise_reduction_ui_to_thx(10) == 10
        && driver::thx::noise_reduction_ui_to_thx(100) == 60
        && driver::thx::noise_reduction_thx_to_ui(60) == 100
        && driver::thx::noise_reduction_thx_to_ui(35) == 55
        && driver::thx::sensitivity_to_db(1) == -60.0
        && driver::thx::sensitivity_to_db(2) == -50.0
        && driver::thx::sensitivity_to_db(5) == -20.0
        && driver::thx::db_to_sensitivity(-50.0) == 2
        && driver::thx::thx_supported_pid(0x056B)
        && driver::thx::thx_supported_pid(0x056C)
        && !driver::thx::thx_supported_pid(0x0567)
        && !driver::thx::thx_supported_pid(0x0568)
        && !driver::thx::thx_supported_pid(0x028D);
    check(
        &mut results,
        thx_ok,
        "Kraken V4 THX controls: HID 0x9E/0x1E firmware speaker EQ status frame, mic noise reduction UI 10..100 <-> THX 10..60 scaling, mic sensitivity 1..5 -> voice gate dB",
    );
    let wired_tabs = catalog::spec_for_pid(0x056B).map(|s| synapsis::app::visible_detail_tabs(&s));
    let keyboard_tabs = catalog::spec_for_pid(0x028D).map(|s| synapsis::app::visible_detail_tabs(&s));
    let ornata_tabs = catalog::spec_for_pid(0x02A1).map(|s| synapsis::app::visible_detail_tabs(&s));
    use synapsis::app::DeviceDetailTab;
    let tabs_ok = wired_tabs.as_ref().map(|t| {
        *t == vec![DeviceDetailTab::Lighting, DeviceDetailTab::Audio, DeviceDetailTab::Mic, DeviceDetailTab::Info]
            && !t.contains(&DeviceDetailTab::Performance)
            && !t.contains(&DeviceDetailTab::Controls)
    }).unwrap_or(false)
        && keyboard_tabs.as_ref().map(|t| {
            t.contains(&DeviceDetailTab::Performance)
                && t.contains(&DeviceDetailTab::Controls)
                && !t.contains(&DeviceDetailTab::Mic)
                && t.first() == Some(&DeviceDetailTab::Lighting)
        }).unwrap_or(false)
        && ornata_tabs.as_ref().map(|t| {
            *t == vec![DeviceDetailTab::Lighting, DeviceDetailTab::Info]
        }).unwrap_or(false);
    check(&mut results, tabs_ok, "device tabs: Kraken V4 shows Lighting, Audio, Mic, Info (no empty Performance/Controls); keyboards keep Performance and Controls; Ornata V3 shows Lighting and Info only");
    let link_cmd_ok = driver::protocol::K64_CMD_GET_LINK == 0x20
        && driver::protocol::K64_CMD_GET_CHROMA == 0x40
        && driver::protocol::K64_CMD_GET_BRIGHTNESS == 0x41;
    check(&mut results, link_cmd_ok, "probe command ids: link 0x20, chroma 0x40, brightness 0x41");
    let probe_tab_ok = catalog::spec_for_pid(0x056B)
        .map(|s| {
            let mut p = driver::DeviceProbe::default();
            p.lighting_answered = true;
            p.audio_answered = 2;
            let tabs = synapsis::app::visible_detail_tabs_with_probe(&s, Some(&p));
            let none = driver::DeviceProbe::default();
            let hidden = synapsis::app::visible_detail_tabs_with_probe(&s, Some(&none));
            tabs == vec![synapsis::app::DeviceDetailTab::Lighting, synapsis::app::DeviceDetailTab::Audio, synapsis::app::DeviceDetailTab::Info]
                && hidden == vec![synapsis::app::DeviceDetailTab::Info]
        })
        .unwrap_or(false);
    check(&mut results, probe_tab_ok, "probe-driven tabs: answered services show, unanswered tabs stay hidden, Info is the fallback");

    // Keyboard and mouse protocol facts from public OpenRazer tables.
    let kb_static = EffectSpec::preset(EffectKind::Static);
    let ext_args = catalog::spec_for_pid(0x028D).map(|s| extended_effect_args_for(&s, VARSTORE, BACKLIGHT_LED, &kb_static)).unwrap_or_default();
    let dpi_args = dpi_stages_args(VARSTORE, 2, &[800, 1600, 35_000]).unwrap_or_default();
    let kb_ext = catalog::spec_for_pid(0x028D).map(|s| driver::uses_extended_matrix(&s) && driver::uses_high_polling(&s)).unwrap_or(false);
    let dad_ext = catalog::spec_for_pid(0x022A).map(|s| driver::uses_extended_matrix(&s) && driver::openrazer_facts::facts(s.pid).and_then(|f| f.lighting).map(|l| l.tx == 0x3F).unwrap_or(false)).unwrap_or(false);
    let mouse_ext = catalog::spec_for_pid(0x00B2).map(|s| !s.capabilities.lighting && !driver::uses_extended_matrix(&s) && driver::uses_high_polling(&s) && s.capabilities.dpi && s.capabilities.polling_rates.contains(&8000)).unwrap_or(false);
    let viper_high = catalog::spec_for_pid(0x00C0).map(|s| !s.capabilities.lighting && !driver::uses_high_polling(&s) && s.capabilities.polling_rates == vec![125, 500, 1000]).unwrap_or(false);
    let keyboard_mouse_ok = ext_args.len() >= 9
        && ext_args[..6] == [VARSTORE, BACKLIGHT_LED, 0x01, 0, 0, 1]
        && dpi_args.len() == 38
        && dpi_args[1] == 2
        && dpi_args[3] == 0
        && dpi_args[10] == 1
        && dpi_args[17] == 2
        && dpi_args[18] == 0x88
        && dpi_args[19] == 0xB8
        && parse_dpi_response(&[0x01, 0x06, 0x40, 0x06, 0x40, 0, 0]) == Ok((1600, 1600))
        && parse_dpi_stages_response(&dpi_args).map(|(s, a)| s == vec![800, 1600, 35_000] && a == 1).unwrap_or(false)
        && parse_polling_rate_response(false, &[0x01]) == Ok(1000)
        && parse_polling_rate_response(true, &[0x00, 0x08]) == Ok(1000)
        && kb_ext
        && dad_ext
        && mouse_ext
        && viper_high;
    check(
        &mut results,
        keyboard_mouse_ok,
        "keyboards and mice: OpenRazer per-PID facts (lighting family, tx, polling command, DPI), DPI stage encoding and read decoders",
    );
    let ornata_ok = catalog::spec_for_pid(0x02A1)
        .map(|s| {
            let c = &s.capabilities;
            let facts = driver::openrazer_facts::facts(0x02A1);
            let effects = facts.map(|f| f.effects).unwrap_or(0);
            let choices = driver::lighting_effect_choices(&s);
            let bw_choices = catalog::spec_for_pid(0x028D).map(|b| driver::lighting_effect_choices(&b).len()).unwrap_or(0);
            c.lighting
                && !c.per_key
                && c.zones == 10
                && !c.dpi
                && c.polling_rates.is_empty()
                && !c.remap
                && !c.macros
                && !c.game_mode
                && !c.hypershift
                && c.onboard_profiles == 0
                && driver::is_ornata_v3(&s)
                && !driver::is_ornata_v3(&catalog::spec_for_pid(0x028D).unwrap_or_else(|| s.clone()))
                && driver::lighting_studio_entry_available(&s) == false
                && choices == vec![EffectKind::Off, EffectKind::Static, EffectKind::Breathing, EffectKind::Spectrum, EffectKind::Wave]
                && choices.iter().all(|k| effects & driver::effect_bit(*k) != 0)
                && choices.iter().all(|k| {
                    let want = match k {
                        EffectKind::Off => 0u8,
                        EffectKind::Static => 1,
                        EffectKind::Breathing => 2,
                        EffectKind::Spectrum => 3,
                        EffectKind::Wave => 4,
                        _ => 0xFF,
                    };
                    extended_effect_args_for(&s, VARSTORE, BACKLIGHT_LED, &EffectSpec::preset(*k)).get(2).copied() == Some(want)
                })
                && effects & driver::openrazer_facts::FX_REACTIVE == 0
                && effects & driver::openrazer_facts::FX_STARLIGHT == 0
                && effects & driver::openrazer_facts::FX_WHEEL == 0
                && bw_choices == 13
        })
        .unwrap_or(false);
    check(
        &mut results,
        ornata_ok,
        "Razer Ornata V3 (0x02A1): 10-zone lighting only, no per-key/remap/polling/DPI/game mode, five on-board effects (Off/Static/Breathing/Spectrum/Wave), no reactive/starlight/wheel, no Studio entry",
    );
    // A saved effect the Ornata cannot run falls back to a supported one.
    let ornata_fallback_ok = catalog::spec_for_pid(0x02A1)
        .map(|s| {
            let mut data = AppData::default();
            let slot = data.settings_for_device("det-02A1", &s);
            slot.lighting.effect = EffectSpec::preset(EffectKind::Starlight);
            let slot = data.settings_for_device("det-02A1", &s);
            slot.lighting.effect.kind == EffectKind::Wave
        })
        .unwrap_or(false);
    check(&mut results, ornata_fallback_ok, "Razer Ornata V3: an unsupported saved lighting effect falls back to Wave");
    // Ornata V3 Wave direction: checked by eye on the real keyboard, the OpenRazer code 0x01
    // ran right to left on the keys, so the Ornata mapping is swapped (0x02 = left to right on
    // the keys, 0x01 = right to left). Other models keep 0x01 = left to right.
    let ornata_wave_swap_ok = catalog::spec_for_pid(0x02A1)
        .map(|s| {
            let other = catalog::spec_for_pid(0x028D).unwrap_or_else(|| s.clone());
            let mut left = EffectSpec::preset(EffectKind::Wave);
            left.params.direction = WaveDirection::LeftToRight;
            let mut right = EffectSpec::preset(EffectKind::Wave);
            right.params.direction = WaveDirection::RightToLeft;
            driver::wave_direction_swapped(&s)
                && !driver::wave_direction_swapped(&other)
                && extended_effect_args_for(&s, VARSTORE, BACKLIGHT_LED, &left) == vec![0x01, 0x05, 0x04, 0x02, 0x28, 0x00]
                && extended_effect_args_for(&s, VARSTORE, BACKLIGHT_LED, &right) == vec![0x01, 0x05, 0x04, 0x01, 0x28, 0x00]
                && extended_effect_args_for(&other, VARSTORE, BACKLIGHT_LED, &left) == vec![0x01, 0x05, 0x04, 0x01, 0x28, 0x00]
        })
        .unwrap_or(false);
    check(
        &mut results,
        ornata_wave_swap_ok,
        "Razer Ornata V3: Wave direction is swapped (byte 0x02 = left to right on the keys, byte 0x01 = right to left); other models keep 0x01 = left to right",
    );
    let dongle_msg = driver::k64_transport_error(K64_WIRELESS_FLAG, "No reply from the headset. Check that it is powered on and linked.".into());
    check(
        &mut results,
        dongle_msg.contains("wireless dongle") && dongle_msg.contains("did not answer") && driver::k64_transport_error(0x00, "No reply from the headset.".into()) == "No reply from the headset.",
        "wireless dongle no-reply error names the dongle and says the headset did not answer",
    );

    // Live mode default, simulation fallback, and optional guard checks.
    let mut engine = DriverEngine::new();
    if driver::platform::live_transport_supported() {
        check(
            &mut results,
            !engine.safety.sim_mode && engine.safety.armed && engine.block_reason(None, &data).is_none(),
            "live mode is the default; writes are not gated by arming",
        );
    } else {
        check(&mut results, engine.block_reason(None, &data) == Some(driver::BlockReason::TransportUnavailable), "live transport unavailable is reported");
    }
    engine.safety.disarm();
    check(&mut results, engine.block_reason(None, &data) == Some(driver::BlockReason::SimulationOnly), "simulation fallback runs commands without device writes");

    let mut settings = data.settings_for_device("self-check-device", &key_spec).clone();
    settings.lighting.effect = EffectSpec::preset(EffectKind::Wave);
    let light = engine.apply_lighting(&key_spec, &settings, None, &data);
    check(&mut results, light.as_deref().map(|m| m.contains("reports")).unwrap_or(false), format!("simulated lighting command runs without hardware: {:?}", light.as_ref().map(|s| s.as_str()).map_err(|e| e.as_str())));
    let perf = engine.apply_performance(&key_spec, &settings, None, &data);
    check(&mut results, perf.is_ok(), format!("simulated DPI and polling commands build valid reports: {:?}", perf.as_ref().map(|s| s.as_str()).map_err(|e| e.as_str())));
    let studio = engine.apply_studio(&key_spec, &data.studio, None, &data);
    let studio_spec = catalog::spec_for_pid(0x056B);
    let studio_kraken = studio_spec
        .as_ref()
        .map(|s| engine.apply_studio(s, &data.studio, None, &data).is_ok())
        .unwrap_or(false);
    check(
        &mut results,
        studio.is_err() && studio_kraken,
        format!("Chroma Studio pushes Kraken frames in simulation and refuses per-key frames for keyboards: {:?}", studio.as_ref().map(|s| s.as_str()).map_err(|e| e.as_str())),
    );
    let info_ok = engine.query_info(&key_spec, None, &data).map(|i| i.serial.starts_with("SYNAPSIS-SIM")).unwrap_or(false);
    check(&mut results, info_ok, "simulated device info query returns structured data");
    let kraken_spec = catalog::spec_for_pid(0x056B);
    let audio_ok = kraken_spec
        .as_ref()
        .map(|s| {
            engine.apply_kraken64_audio(s, &AudioSettings::default(), None, &data)
                .map(|m| m.contains("64-byte Kraken frame") && m.contains("game/chat 10/20") && m.contains("headset mic mute off"))
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let audio_read_ok = kraken_spec
        .as_ref()
        .map(|s| {
            engine
                .read_kraken64_audio(s, None, &data)
                .map(|rb| {
                    rb.eq_preset == Some(K64_EQ_GAME)
                        && rb.mic_eq_preset == Some(K64_MIC_EQ_BOOST)
                        && rb.mic_mute == Some(false)
                        && rb.sidetone_enabled == Some(false)
                        && rb.sidetone_level == Some(8)
                        && rb.game_chat == Some(10)
                        && rb.wireless_timeout == Some(0)
                        && rb.speaker_eq_status == Some(true)
                        && rb.summary().contains("game/chat 10/20")
                        && rb.summary().contains("wireless timeout off")
                        && rb.summary().contains("firmware speaker EQ status on (HID 0x1E)")
                })
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let timeout_cmd_ok = kraken_spec
        .as_ref()
        .map(|s| {
            let set = engine.set_kraken64_wireless_timeout(s, 30, None, &data);
            let off = engine.set_kraken64_wireless_timeout(s, 0, None, &data);
            set.as_deref().map(|m| m.contains("SET 0xAC") && m.contains("30 min")).unwrap_or(false)
                && off.as_deref().map(|m| m.contains("off")).unwrap_or(false)
                && !engine
                    .apply_kraken64_audio(s, &AudioSettings::default(), None, &data)
                    .map(|m| m.contains("wireless timeout"))
                    .unwrap_or(true)
        })
        .unwrap_or(false);
    let mut guard_data = data.clone();
    guard_data.settings.audio_guard = true;
    let endpoint_gate = engine.audio_endpoint_block(&guard_data).is_some();
    check(&mut results, audio_ok && audio_read_ok && timeout_cmd_ok && endpoint_gate, "Kraken V4 audio commands simulate without hardware; GET read returns device values (including GET 0x2C timeout); timeout SET 0xAC is its own write path; Audio Guard blocks Windows endpoint access");
    let check_macro = synapsis::core::macro_engine::MacroDef::new("self-check-macro", "Self-check macro");
    let macro_block = engine.play_macro_live(&check_macro, &data).is_err();
    check(&mut results, macro_block, "live macro playback is refused when live mode is off");
    let mut macro_game_engine = DriverEngine::new();
    let mut macro_game_data = data.clone();
    macro_game_data.settings.block_during_games = false;
    macro_game_engine.apply_processes(vec!["cod.exe".into()], &macro_game_data);
    let macro_game_err = macro_game_engine.play_macro_live(&check_macro, &macro_game_data).err().unwrap_or_default();
    let macro_game_refused = macro_game_err.contains("cod.exe") && macro_game_err.contains("Nothing was sent") && !macro_game_engine.macro_running();
    macro_game_engine.cancel_macro();
    macro_game_engine.safety.disarm();
    check(
        &mut results,
        macro_game_refused && !macro_game_data.settings.block_during_games,
        "live macro playback is always refused while a game is running, even with Pause writes in games OFF, and sends nothing",
    );
    let mut fullscreen_engine = DriverEngine::new();
    fullscreen_engine.apply_detection(
        vec!["explorer.exe".into(), "SomeUnlinkedGame-Win64-Shipping.exe".into()],
        Some("SomeUnlinkedGame-Win64-Shipping.exe".into()),
        &data,
    );
    let fullscreen_blocks = fullscreen_engine.game_running() == Some("someunlinkedgame-win64-shipping.exe")
        && fullscreen_engine.audio_endpoint_block(&data).map(|r| r.contains("someunlinkedgame-win64-shipping.exe")).unwrap_or(false);
    let mut shell_engine = DriverEngine::new();
    shell_engine.apply_detection(vec!["explorer.exe".into()], Some("explorer.exe".into()), &data);
    let shell_ignored = shell_engine.game_running().is_none() && shell_engine.audio_endpoint_block(&data).is_none();
    check(
        &mut results,
        fullscreen_blocks && shell_ignored,
        "unlinked foreground fullscreen app is detected as a running game and blocks audio endpoints; shell fullscreen windows are ignored",
    );

    if driver::platform::live_transport_supported() {
        let live = engine.safety.arm().is_ok();
        engine.apply_processes(vec!["RazerAppEngine.exe".into()], &data);
        let synapse_ok = engine.block_reason(Some(&key_spec), &data).is_none();
        engine.apply_processes(vec!["cod.exe".into()], &data);
        let game_allowed_by_default = engine.block_reason(None, &data).is_none();
        let mut pause = data.clone();
        pause.settings.block_during_games = true;
        let game_blocks = matches!(engine.block_reason(None, &pause), Some(driver::BlockReason::GameRunning(_)));
        engine.apply_processes(vec!["explorer.exe".into()], &data);
        let headset_allowed_by_default = catalog::spec_for_pid(0x056C)
            .map(|h| engine.block_reason(Some(&h), &data).is_none())
            .unwrap_or(false);
        let mut audio_block = data.clone();
        audio_block.settings.audio_guard = true;
        let headset_audio_guard = catalog::spec_for_pid(0x056C)
            .map(|h| engine.block_reason(Some(&h), &audio_block) == Some(driver::BlockReason::AudioGuard))
            .unwrap_or(false);
        engine.cancel_macro();
        engine.safety.disarm();
        check(
            &mut results,
            live && synapse_ok && game_allowed_by_default && game_blocks && headset_allowed_by_default && headset_audio_guard && engine.safety.sim_mode,
            "live mode works with Razer Synapse running; optional pause-in-games and Audio Guard switches block only when ON",
        );
    } else {
        check(&mut results, engine.safety.arm().is_err(), "live mode is unavailable without a live transport");
    }

    // Clean up temporary state; nothing outside the temp folder was used.
    let _ = std::fs::remove_dir_all(&temp);

    let failed = results.iter().filter(|(ok, _)| !ok).count();
    println!("Synapsis self-check (no hardware handles, no audio endpoints)");
    for (ok, text) in &results {
        println!("  [{}] {text}", if *ok { "PASS" } else { "FAIL" });
    }
    println!("{} passed, {} failed", results.len() - failed, failed);
    failed == 0
}

// Keep protocol re-exports used by the CLI build.
#[allow(dead_code)]
fn _touch() {
    let _ = LogLevel::Info;
    let _ = STATUS_SUCCESS;
}
