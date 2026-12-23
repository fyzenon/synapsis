//! Console and stdio handling for the Windows GUI-subsystem release build.
//!
//! A normal launch (no arguments) never attaches to a console. stdout and stderr go to the
//! application log file only when the Debug log switch is on; with the switch off (the
//! default) they go to NUL, so no log file is created. A launch with command-line arguments
//! keeps inherited or redirected standard handles, or attaches to the parent terminal console
//! (opening CONOUT$ when needed), so CLI checks print in that terminal. If no terminal can be
//! reached, stdout and stderr fall back to the log file when Debug log is on, otherwise NUL.

use std::path::Path;

/// Prepare stdout and stderr before any argument parsing or printing.
/// `args` are the command-line arguments without the program name. `debug_log` is the saved
/// Debug log switch: the log file is opened only when it is true.
pub fn prepare(args: &[String], log_path: &Path, debug_log: bool) {
    imp::prepare(args, log_path, debug_log);
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::fs::OpenOptions;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, GENERIC_READ, GENERIC_WRITE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE, STD_HANDLE,
    };

    fn valid(handle: HANDLE) -> bool {
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }

    fn std_handle(which: STD_HANDLE) -> HANDLE {
        unsafe { GetStdHandle(which) }
    }

    /// Append handle for the log file. The handle stays open for the life of the process.
    fn log_handle(log_path: &Path) -> Option<HANDLE> {
        if let Some(parent) = log_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        // Share delete so the log rotation rename can move synapsis.log while this handle is
        // open for the life of the process.
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(log_path)
            .ok()?;
        let handle: HANDLE = file.as_raw_handle();
        // Keep the file handle open: the standard handles point at it until process exit.
        std::mem::forget(file);
        Some(handle)
    }

    /// Open the active console's output buffer for writing (after AttachConsole).
    fn open_console_output() -> Option<HANDLE> {
        open_device("CONOUT$", GENERIC_WRITE | GENERIC_READ)
    }

    /// Open a device by name. Used for CONOUT$ and, if the log cannot be opened, NUL so that
    /// later prints never fail on an invalid standard handle.
    fn open_device(name: &str, access: u32) -> Option<HANDLE> {
        let wide: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        valid(handle).then_some(handle)
    }

    /// Diagnostics sink when Debug log is on: the log file, or NUL when the log cannot be created.
    fn fallback_sink(log_path: &Path) -> Option<HANDLE> {
        log_handle(log_path).or_else(|| open_device("NUL", GENERIC_WRITE))
    }

    /// NUL sink used when Debug log is off: prints never fail and no file is created or appended.
    fn nul_sink() -> Option<HANDLE> {
        open_device("NUL", GENERIC_WRITE)
    }

    pub fn prepare(args: &[String], log_path: &Path, debug_log: bool) {
        if args.is_empty() || args.iter().all(|a| a == "--startup") {
            // Normal launch (double-click, or a terminal with no arguments) and the Windows
            // startup entry (--startup): never attach to a console. The release exe is a GUI
            // program, so no console window opens. stdout and stderr go to the app log only
            // when Debug log is on; otherwise they go to NUL and no log file is touched.
            let sink = if debug_log { fallback_sink(log_path) } else { nul_sink() };
            if let Some(sink) = sink {
                unsafe {
                    SetStdHandle(STD_OUTPUT_HANDLE, sink);
                    SetStdHandle(STD_ERROR_HANDLE, sink);
                }
            }
            return;
        }

        // Started with arguments: keep valid inherited or redirected handles (pipes, files or an
        // inherited console), otherwise attach to the parent terminal console.
        let saved_out = std_handle(STD_OUTPUT_HANDLE);
        let saved_err = std_handle(STD_ERROR_HANDLE);
        let have_out = valid(saved_out);
        let have_err = valid(saved_err);
        if !have_out || !have_err {
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
            // AttachConsole must not replace handles that were already redirected.
            if have_out {
                unsafe { SetStdHandle(STD_OUTPUT_HANDLE, saved_out) };
            }
            if have_err {
                unsafe { SetStdHandle(STD_ERROR_HANDLE, saved_err) };
            }
        }
        let mut out = std_handle(STD_OUTPUT_HANDLE);
        let mut err = std_handle(STD_ERROR_HANDLE);
        if !valid(out) || !valid(err) {
            // After a successful attach the handles usually point at the console already; open
            // CONOUT$ explicitly if they do not, or if the process already had a console.
            let console = open_console_output();
            if !valid(out) {
                if let Some(h) = console {
                    unsafe { SetStdHandle(STD_OUTPUT_HANDLE, h) };
                    out = h;
                }
            }
            if !valid(err) {
                if let Some(h) = console {
                    unsafe { SetStdHandle(STD_ERROR_HANDLE, h) };
                    err = h;
                }
            }
        }
        // No terminal reachable (for example a shortcut with arguments): keep diagnostics in the
        // log file when Debug log is on; otherwise send them to NUL (no file is created).
        if !valid(out) || !valid(err) {
            let sink = if debug_log { fallback_sink(log_path) } else { nul_sink() };
            if let Some(sink) = sink {
                if !valid(out) {
                    unsafe { SetStdHandle(STD_OUTPUT_HANDLE, sink) };
                }
                if !valid(err) {
                    unsafe { SetStdHandle(STD_ERROR_HANDLE, sink) };
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    pub fn prepare(_args: &[String], _log_path: &Path, _debug_log: bool) {}
}
