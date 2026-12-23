//! Single-instance guard for the desktop UI.
//!
//! A normal GUI launch takes a per-session named mutex (`Local\Synapsis.SingleInstance`). If
//! another Synapsis already owns it, this process never creates a window, a tray icon or a HID
//! session: it asks the running instance to open its window (the same "Open" notification the
//! tray icon sends, so the running UI thread shows/restores the window itself) and exits.
//! If the running instance is on its way out (tray Exit, update restart) when the second launch
//! arrives, the mutex is released while this process waits: it then takes the mutex itself and
//! starts normally, so a launch during an exit never leaves zero Synapsis apps running.
//! CLI flags (`--self-check`, `--version`, `--scan`, `--update-install`, ...) return before this
//! guard runs, so they always work while the GUI is open.
//!
//! There is no environment override: every GUI launch, including --startup and test launches,
//! uses the one shared mutex, so two Synapsis apps can never run at the same time.

/// Result of the single-instance check for a GUI launch.
pub enum Launch {
    /// This process owns the single-instance mutex and may open the window.
    Primary,
    /// Another Synapsis owns the mutex and keeps running. `asked` is true when it received the
    /// Open request (its tray window took the message).
    Existing { asked: bool },
}

#[cfg(windows)]
mod imp {
    use super::Launch;
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    /// Keeps the first instance's mutex handle open for the whole process lifetime.
    static MUTEX: OnceLock<usize> = OnceLock::new();

    fn open_mutex(name: &[u16]) -> (*mut core::ffi::c_void, bool) {
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return (handle, false);
        }
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        (handle, already_exists)
    }

    /// Decide whether this process may open the GUI window. When another instance owns the
    /// mutex, ask it to open its window and return `Existing`; when it exits while we wait,
    /// take the mutex and return `Primary`.
    pub fn acquire() -> Launch {
        let name: Vec<u16> = "Local\\Synapsis.SingleInstance".encode_utf16().chain(std::iter::once(0)).collect();
        let mut asked = false;
        for _ in 0..100 {
            let (handle, already_exists) = open_mutex(&name);
            if handle.is_null() {
                // Could not create the mutex: fail open so the app can still start.
                return Launch::Primary;
            }
            if !already_exists {
                let _ = MUTEX.set(handle as usize);
                return Launch::Primary;
            }
            unsafe { CloseHandle(handle) };
            if synapsis::tray::signal_existing_open() {
                asked = true;
                // The running instance owns the tray window and received the Open request.
                // Make sure it is still running after a moment: if it was on its way out (tray
                // Exit or an update restart), the next pass takes the mutex instead.
                std::thread::sleep(Duration::from_millis(250));
                let (probe, still_there) = open_mutex(&name);
                if probe.is_null() {
                    return Launch::Existing { asked };
                }
                unsafe { CloseHandle(probe) };
                if still_there {
                    return Launch::Existing { asked };
                }
            } else {
                // The running instance may still be creating its tray window; retry.
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        Launch::Existing { asked }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Launch;

    pub fn acquire() -> Launch {
        Launch::Primary
    }
}

pub use imp::acquire;
