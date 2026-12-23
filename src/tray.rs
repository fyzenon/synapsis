//! Windows tray icon, startup registration and main-window restore helpers.
//!
//! One tray icon is owned by a hidden message window on a background thread. A left click,
//! a double click, or the "Open Synapsis" menu command sends `Open` to the UI thread, which is
//! the only thread that shows or hides the main window (no Win32 calls on the window from the
//! tray thread). A right click shows a menu: "Open Synapsis", "Check For Updates", "Exit Synapsis".
//! The menu is drawn by Windows, the icon is drawn here pixel by pixel (no Razer file is used).

use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    Exit,
    CheckUpdates,
}

#[cfg(windows)]
mod imp {
    use super::{Receiver, TrayEvent};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null;
    use std::ptr::null_mut;
    use std::sync::mpsc::{self, Sender};
    use std::sync::Mutex;
    use std::thread;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    use windows_sys::Win32::Graphics::Gdi::{
        DeleteDC, DeleteObject, GetDC, ReleaseDC, CreateBitmap, CreateCompatibleDC, CreateDIBSection, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowW, GetCursorPos,
        GetMessageW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        PostQuitMessage, PostMessageW, RegisterClassW, SetForegroundWindow,
        TrackPopupMenu, TranslateMessage, WNDCLASSW, HICON, HMENU, ICONINFO, MF_SEPARATOR,
        MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
        WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WS_OVERLAPPED,
    };

    static TRAY_TX: Mutex<Option<Sender<TrayEvent>>> = Mutex::new(None);
    /// egui context used to wake the UI at once when a tray event arrives (no polling timer).
    static TRAY_WAKE: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);
    const TRAY_CALLBACK: u32 = WM_APP + 1;
    const CMD_OPEN: usize = 1;
    const CMD_EXIT: usize = 2;
    const CMD_CHECK: usize = 3;
    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "Synapsis";

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe fn send_event(ev: TrayEvent) {
        if let Ok(guard) = TRAY_TX.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(ev);
            }
        }
        let wake = TRAY_WAKE.lock().ok().and_then(|g| g.clone());
        if let Some(ctx) = wake {
            ctx.request_repaint();
        }
    }

    /// Draw the Synapsis tray icon: a rounded dark tile with a green ring and a small green
    /// waveform mark. Pixels are written here, so no external image file is loaded.
    unsafe fn make_icon() -> HICON {
        let screen = GetDC(null_mut());
        let mem = CreateCompatibleDC(screen);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 32,
            biHeight: -32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut core::ffi::c_void = null_mut();
        let hbm = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            if !mem.is_null() { DeleteDC(mem); }
            if !screen.is_null() { ReleaseDC(null_mut(), screen); }
            return null_mut();
        }
        let px = bits as *mut u8;
        let mut mask_bits = [0u8; 128];
        for y in 0..32usize {
            for x in 0..32usize {
                let dx = x as f32 - 15.5;
                let dy = y as f32 - 15.5;
                let corner = (x < 7 && y < 7) || (x > 24 && y < 7) || (x < 7 && y > 24) || (x > 24 && y > 24);
                let rounded_corner = corner && {
                    let cx = if x < 7 { 7.0 } else if x > 24 { 24.0 } else { x as f32 };
                    let cy = if y < 7 { 7.0 } else if y > 24 { 24.0 } else { y as f32 };
                    let ddx = x as f32 - cx;
                    let ddy = y as f32 - cy;
                    ddx * ddx + ddy * ddy > 36.0
                };
                let transparent = (x < 2 || x > 29 || y < 2 || y > 29) || rounded_corner;
                let mut bgra = [0x0Au8, 0x0Au8, 0x0Au8, 0xFFu8];
                let r = (dx * dx + dy * dy).sqrt();
                if (9.0..=12.6).contains(&r) {
                    bgra = [0x2C, 0xD6, 0x44, 0xFF];
                }
                // Small waveform bars inside the ring.
                let inside = r < 7.5;
                if inside && ((x >= 10 && x <= 11 && y >= 11 && y <= 20) || (x >= 15 && x <= 16 && y >= 9 && y <= 22) || (x >= 20 && x <= 21 && y >= 12 && y <= 19)) {
                    bgra = [0x2C, 0xD6, 0x44, 0xFF];
                }
                if transparent {
                    bgra = [0, 0, 0, 0];
                    mask_bits[y * 4 + x / 8] |= 1 << (7 - (x % 8));
                }
                let idx = (y * 32 + x) * 4;
                px.add(idx).write(bgra[0]);
                px.add(idx + 1).write(bgra[1]);
                px.add(idx + 2).write(bgra[2]);
                px.add(idx + 3).write(bgra[3]);
            }
        }
        let mask = CreateBitmap(32, 32, 1, 1, mask_bits.as_ptr() as *const core::ffi::c_void);
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: hbm,
        };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(mask as _);
        DeleteObject(hbm as _);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        icon
    }

    /// Ask the running instance (another process, or this one) to open its main window.
    /// Posts the same "Open" notification the tray icon sends to the first instance's tray
    /// window. Returns false when no Synapsis tray window exists yet.
    pub fn signal_existing_open() -> bool {
        let class_name = wide("SynapsisTrayWindow");
        unsafe {
            let hwnd = FindWindowW(class_name.as_ptr(), null());
            if hwnd.is_null() {
                return false;
            }
            PostMessageW(hwnd, TRAY_CALLBACK, 0, WM_LBUTTONUP as LPARAM) != 0
        }
    }

    unsafe extern "system" fn enum_main_window(hwnd: HWND, lparam: LPARAM) -> i32 {
        let found = &mut *(lparam as *mut isize);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != std::process::id() {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut title = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        if copied > 0 && String::from_utf16_lossy(&title[..copied as usize]) == "Synapsis" {
            *found = hwnd as isize;
            return 0;
        }
        1
    }

    /// Cached handle of this process's main window. The window is created once per process, so
    /// the first lookup by title is kept and later cloak calls use the handle directly.
    static MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    fn main_window_hwnd() -> HWND {
        let cached = MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed);
        if cached != 0 {
            return cached as HWND;
        }
        let mut found: isize = 0;
        unsafe {
            EnumWindows(Some(enum_main_window), &mut found as *mut isize as LPARAM);
        }
        if found != 0 {
            MAIN_HWND.store(found, std::sync::atomic::Ordering::Relaxed);
        }
        found as HWND
    }

    /// Hide or show the main window with the Desktop Window Manager cloak.
    /// A cloaked window keeps its normal style, taskbar flag, size and place, but DWM does not
    /// draw it: it is invisible and does not take clicks. This is the tray-hide state: the window
    /// is never minimized, moved off screen or restyled, so Windows cannot move it to a screen
    /// corner and a minimized window frame can never be left behind. Cloaking a WS_VISIBLE window
    /// also excludes it from the taskbar and Alt+Tab. Call from the UI thread that owns the window.
    pub fn set_main_window_cloaked(cloaked: bool) -> bool {
        let hwnd = main_window_hwnd();
        if hwnd.is_null() {
            return false;
        }
        let value: u32 = if cloaked { 1 } else { 0 };
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK as u32,
                &value as *const u32 as *const _,
                4,
            )
        };
        hr >= 0
    }

    unsafe fn show_menu(hwnd: HWND) {
        let menu: HMENU = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open = wide("Open Synapsis");
        let check = wide("Check For Updates");
        let exit = wide("Exit Synapsis");
        AppendMenuW(menu, MF_STRING, CMD_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_CHECK, check.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
        AppendMenuW(menu, MF_STRING, CMD_EXIT, exit.as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            null_mut(),
        ) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match cmd {
            CMD_OPEN => {
                send_event(TrayEvent::Open);
            }
            CMD_CHECK => {
                send_event(TrayEvent::CheckUpdates);
            }
            CMD_EXIT => {
                send_event(TrayEvent::Exit);
                PostQuitMessage(0);
            }
            _ => {}
        }
    }

    unsafe extern "system" fn tray_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            TRAY_CALLBACK => {
                match lparam as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => send_event(TrayEvent::Open),
                    WM_RBUTTONUP => show_menu(hwnd),
                    _ => {}
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn spawn_tray(ctx: eframe::egui::Context) -> Result<Receiver<TrayEvent>, String> {
        let (tx, rx) = mpsc::channel::<TrayEvent>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        if let Ok(mut guard) = TRAY_TX.lock() {
            *guard = Some(tx);
        }
        if let Ok(mut guard) = TRAY_WAKE.lock() {
            *guard = Some(ctx);
        }
        thread::Builder::new()
            .name("synapsis-tray".into())
            .spawn(move || {
                // Round 21: a panic in the tray thread is logged and shown as a short notice.
                let _ = crate::crash::guard_background("tray thread", (), move || unsafe {
                let hinst = GetModuleHandleW(null_mut());
                let class_name = wide("SynapsisTrayWindow");
                let title = wide("Synapsis Tray");
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(tray_wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: null_mut(),
                    hCursor: null_mut(),
                    hbrBackground: null_mut(),
                    lpszMenuName: null_mut(),
                    lpszClassName: class_name.as_ptr(),
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    hinst,
                    null_mut(),
                );
                if hwnd.is_null() {
                    let _ = ready_tx.send(Err("could not create tray window".into()));
                    return;
                }
                let icon = make_icon();
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = hwnd;
                nid.uID = 1;
                nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                nid.uCallbackMessage = TRAY_CALLBACK;
                nid.hIcon = icon;
                let tip = wide("Synapsis");
                for (i, ch) in tip.iter().take(127).enumerate() {
                    nid.szTip[i] = *ch;
                }
                let added = Shell_NotifyIconW(NIM_ADD, &nid);
                if added == 0 {
                    let _ = ready_tx.send(Err("Shell_NotifyIconW failed".into()));
                    DestroyWindow(hwnd);
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                if !icon.is_null() {
                    DeleteObject(icon as _);
                }
                DestroyWindow(hwnd);
                });
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(rx),
            Ok(Err(err)) => Err(err),
            Err(_) => Err("tray icon did not start in time".into()),
        }
    }

    fn open_run_key(sam: u32, create: bool) -> Result<HKEY, String> {
        let sub = wide(RUN_SUBKEY);
        let mut hkey: HKEY = null_mut();
        unsafe {
            let err = if create {
                let mut disp = 0u32;
                RegCreateKeyExW(
                    windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
                    sub.as_ptr(),
                    0,
                    null_mut(),
                    REG_OPTION_NON_VOLATILE,
                    sam,
                    null_mut(),
                    &mut hkey,
                    &mut disp,
                )
            } else {
                RegOpenKeyExW(
                    windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
                    sub.as_ptr(),
                    0,
                    sam,
                    &mut hkey,
                )
            };
            if err != 0 {
                return Err(format!("registry open failed ({err})"));
            }
        }
        Ok(hkey)
    }

    /// Write or remove `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Synapsis`.
    pub fn apply_autostart(enabled: bool) -> Result<(), String> {
        let name = wide(RUN_VALUE);
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("could not find exe path: {e}"))?;
            // The startup entry passes --startup so the app can tell a Windows startup launch
            // from a normal double-click. There is one Run value, so no duplicate entry exists.
            let command = format!("\"{}\" --startup", exe.display());
            let data = wide(&command);
            let hkey = open_run_key(KEY_SET_VALUE, true)?;
            let err = unsafe {
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr() as *const u8,
                    (data.len() * 2) as u32,
                )
            };
            unsafe { RegCloseKey(hkey) };
            if err != 0 {
                return Err(format!("registry write failed ({err})"));
            }
            return Ok(());
        }
        let mut hkey: HKEY = null_mut();
        let sub = wide(RUN_SUBKEY);
        let open_err = unsafe {
            RegOpenKeyExW(
                windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
                sub.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_err != 0 {
            return Ok(()); // Key not present: nothing to remove.
        }
        let err = unsafe { RegDeleteValueW(hkey, name.as_ptr()) };
        unsafe { RegCloseKey(hkey) };
        if err != 0 && err != 2 {
            return Err(format!("registry delete failed ({err})"));
        }
        Ok(())
    }

    /// Read the current HKCU Run value for Synapsis, if the entry exists.
    fn read_run_value() -> Option<String> {
        use windows_sys::Win32::System::Registry::{RegQueryValueExW, KEY_READ};
        let name = wide(RUN_VALUE);
        let hkey = open_run_key(KEY_READ, false).ok()?;
        let mut ty = 0u32;
        let mut size = 0u32;
        let err = unsafe {
            RegQueryValueExW(hkey, name.as_ptr(), null_mut(), &mut ty, null_mut(), &mut size)
        };
        if err != 0 || size == 0 {
            unsafe { RegCloseKey(hkey) };
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let err = unsafe {
            RegQueryValueExW(
                hkey,
                name.as_ptr(),
                null_mut(),
                &mut ty,
                buf.as_mut_ptr(),
                &mut size,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if err != 0 {
            return None;
        }
        let u16s: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        // REG_SZ data can include the terminating NUL in the returned size; strip it so the
        // --startup flag test and the path check see the clean command line.
        Some(String::from_utf16_lossy(&u16s).trim_end_matches('\0').to_string())
    }

    /// True when a Run value points at this executable.
    fn run_value_matches_own(value: &str) -> bool {
        let own = std::env::current_exe().map(|p| p.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        !own.is_empty() && value.to_ascii_lowercase().contains(&own)
    }

    fn run_value_has_startup_flag(value: &str) -> bool {
        value.split_whitespace().any(|a| a.trim_matches('"').eq_ignore_ascii_case("--startup"))
    }

    /// True when the Run value exists and points at this executable.
    pub fn autostart_registered() -> bool {
        read_run_value().map(|v| run_value_matches_own(&v)).unwrap_or(false)
    }

    /// When "Start Synapsis with Windows" is ON and the single Run value already points at this
    /// exe but was written by an older version without `--startup`, rewrite that same value
    /// once with `--startup`. Returns true when the value was updated.
    pub fn ensure_startup_flag(start_with_windows: bool) -> Result<bool, String> {
        if !start_with_windows {
            return Ok(false);
        }
        let Some(value) = read_run_value() else { return Ok(false) };
        if !run_value_matches_own(&value) || run_value_has_startup_flag(&value) {
            return Ok(false);
        }
        apply_autostart(true)?;
        Ok(true)
    }
}

#[cfg(windows)]
pub use imp::{apply_autostart, autostart_registered, ensure_startup_flag, set_main_window_cloaked, signal_existing_open, spawn_tray};

#[cfg(not(windows))]
mod imp {
    use super::{Receiver, TrayEvent};
    pub fn spawn_tray(_ctx: eframe::egui::Context) -> Result<Receiver<TrayEvent>, String> {
        Err("tray is available on Windows only".into())
    }
    pub fn apply_autostart(_enabled: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn autostart_registered() -> bool {
        false
    }
    pub fn ensure_startup_flag(_start_with_windows: bool) -> Result<bool, String> {
        Ok(false)
    }
    pub fn signal_existing_open() -> bool {
        false
    }
    pub fn set_main_window_cloaked(_cloaked: bool) -> bool {
        false
    }
}

#[cfg(not(windows))]
pub use imp::{apply_autostart, autostart_registered, ensure_startup_flag, set_main_window_cloaked, signal_existing_open, spawn_tray};
