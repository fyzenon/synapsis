//! Single-instance guard for the desktop UI.
//!
//! A normal GUI launch takes a per-session named mutex (`Local\Synapsis.SingleInstance`). If
//! another Synapsis already owns it, this process never creates a window, a tray icon or a HID
//! session: it asks the running instance to open its window (the same "Open" notification the
//! tray icon sends, so the running UI thread shows/restores the window itself) and exits.
//! CLI flags (`--self-check`, `--version`, `--scan`, `--update-install`, ...) return before this
//! guard runs, so they always work while the GUI is open.
//!
//! There is no environment override: every GUI launch, including --startup and test launches,
//! uses the one shared mutex, so two Synapsis apps can never run at the same time.

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    /// Keeps the first instance's mutex handle open for the whole process lifetime.
    static MUTEX: OnceLock<usize> = OnceLock::new();

    /// Returns true when this process may open the GUI window. Returns false after asking the
    /// running instance to open its window.
    pub fn acquire() -> bool {
        let name: Vec<u16> = "Local\\Synapsis.SingleInstance".encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            // Could not create the mutex: fail open so the app can still start.
            return true;
        }
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            unsafe { CloseHandle(handle) };
            raise_existing_window();
            return false;
        }
        let _ = MUTEX.set(handle as usize);
        true
    }

    /// Ask the first instance to show/restore its window. The first instance may still be
    /// creating its tray window while this second launch starts, so retry for up to 6 seconds.
    fn raise_existing_window() {
        for _ in 0..100 {
            if synapsis::tray::signal_existing_open() {
                return;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn acquire() -> bool {
        true
    }
}

pub use imp::acquire;
