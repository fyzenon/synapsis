//! Single-instance guard for the desktop UI.
//!
//! A normal GUI launch takes a per-session named mutex. If another Synapsis window already owns
//! it, this process does not open a second window or a second HID session: it finds the existing
//! Synapsis window (same executable preferred, any visible Synapsis window as a fallback),
//! restores it if minimized, brings it to the front and exits. CLI flags (`--self-check`,
//! `--version`, `--scan`, ...) return before this guard runs, so they always work while the GUI is open.

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, FALSE, HWND, LPARAM, TRUE};
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOP, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };

    /// Keeps the first instance's mutex handle open for the whole process lifetime.
    static MUTEX: OnceLock<usize> = OnceLock::new();

    /// Returns true when this process may open the GUI window. Returns false after raising the
    /// window of the instance that already owns the single-instance mutex.
    pub fn acquire() -> bool {
        // Check hook: SYNAPSIS_INSTANCE_MUTEX gives a check launch its own single-instance name so
        // it can run beside an already open copy. Normal launches use the shared name below.
        let mutex = match std::env::var("SYNAPSIS_INSTANCE_MUTEX") {
            Ok(v) if !v.trim().is_empty() => format!("Local\\{}", v.trim()),
            _ => "Local\\Synapsis.SingleInstance".to_string(),
        };
        let name: Vec<u16> = mutex.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), FALSE, name.as_ptr()) };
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

    struct Search {
        own_pid: u32,
        own_exe: String,
        own_name: String,
        found: Option<HWND>,
        fallback: Option<HWND>,
    }

    fn normalize_path(path: &str) -> String {
        let trimmed = path.trim().trim_start_matches(r"\\?\");
        trimmed.replace('/', "\\").to_ascii_lowercase()
    }

    unsafe fn process_image_path(pid: u32) -> Option<String> {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok != 0 && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }

    fn same_app(exe_path: &str, search: &Search) -> bool {
        if !search.own_exe.is_empty() {
            return normalize_path(exe_path) == search.own_exe;
        }
        if search.own_name.is_empty() {
            return false;
        }
        let lower = exe_path.replace('/', "\\").to_ascii_lowercase();
        lower.ends_with(&format!("\\{}", search.own_name)) || lower == search.own_name
    }

    unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut Search);
        // Hidden (tray) Synapsis windows are also valid: a second launch must bring the
        // existing window forward even when the first instance is in the tray.
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return TRUE;
        }
        let mut title = vec![0u16; title_len as usize + 1];
        let copied = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        if copied <= 0 {
            return TRUE;
        }
        if String::from_utf16_lossy(&title[..copied as usize]) != "Synapsis" {
            return TRUE;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == search.own_pid {
            return TRUE;
        }
        // Any visible Synapsis window from another process is a fallback, even when its
        // executable path cannot be read or differs (for example dist\synapsis.exe versus
        // target\release\synapsis.exe).
        if search.fallback.is_none() {
            search.fallback = Some(hwnd);
        }
        let Some(exe) = process_image_path(pid) else {
            return TRUE;
        };
        if !same_app(&exe, search) {
            return TRUE;
        }
        search.found = Some(hwnd);
        FALSE // Stop enumeration: the existing Synapsis window was found.
    }

    unsafe fn bring_to_front(hwnd: HWND) {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        // Put the existing window at the top of the z-order, then claim the foreground. The
        // second launch process was just started by the user, so it may set the foreground window.
        SetWindowPos(hwnd, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }

    fn raise_existing_window() {
        let own_pid = std::process::id();
        let own_path = std::env::current_exe().ok();
        let own_exe = own_path
            .as_ref()
            .map(|p| normalize_path(&p.to_string_lossy()))
            .unwrap_or_default();
        let own_name = own_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        // The first instance may still be creating its window while the second one starts.
        for _ in 0..60 {
            let mut search = Search { own_pid, own_exe: own_exe.clone(), own_name: own_name.clone(), found: None, fallback: None };
            unsafe {
                EnumWindows(Some(enum_window), &mut search as *mut Search as LPARAM);
                // Prefer the window from the same executable; fall back to any visible Synapsis
                // window so a second copy in another folder still brings the running app forward.
                if let Some(hwnd) = search.found.or(search.fallback) {
                    bring_to_front(hwnd);
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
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
