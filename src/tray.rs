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

#[cfg(target_os = "linux")]
mod imp {
    //! Linux tray: one StatusNotifierItem (KDE/AppIndicator protocol, also served by the
    //! GNOME AppIndicator extension) with a com.canonical.dbusmenu menu (Open Synapsis,
    //! Check For Updates, Exit Synapsis). When no StatusNotifierWatcher runs on the session
    //! bus, spawn_tray returns an error and the app shows its own menu bar with the same
    //! actions (and closing the window exits). Autostart is a single XDG desktop entry in
    //! ~/.config/autostart that passes --startup; a normal launch never starts hidden.
    use super::{Receiver, TrayEvent};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;

    use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

    static TRAY_TX: Mutex<Option<Sender<TrayEvent>>> = Mutex::new(None);
    static TRAY_WAKE: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);
    static OPEN_REQUESTED: AtomicBool = AtomicBool::new(false);

    /// Ask the running app to show and focus its main window. Safe from any thread and before
    /// the UI starts; the UI takes the request on its next frame. Used by the single-instance
    /// socket, so a second launch raises the window even without a StatusNotifier tray host.
    pub fn request_open() {
        OPEN_REQUESTED.store(true, Ordering::SeqCst);
        let wake = TRAY_WAKE.lock().ok().and_then(|g| g.clone());
        if let Some(ctx) = wake {
            ctx.request_repaint();
        }
    }

    /// True once when the UI must show and focus the main window for a pending open request.
    pub fn take_open_request() -> bool {
        OPEN_REQUESTED.swap(false, Ordering::SeqCst)
    }
    pub const TRAY_SERVICE: &str = "org.synapsis.Tray";
    const SNI_PATH: &str = "/StatusNotifierItem";
    const MENU_PATH: &str = "/MenuBar";
    const ITEM_OPEN: i32 = 1001;
    const ITEM_CHECK: i32 = 1002;
    const ITEM_EXIT: i32 = 1003;

    fn send_event(ev: TrayEvent) {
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

    /// 32x32 ARGB icon drawn here (same look as the Windows tray icon: dark rounded tile,
    /// green ring, green waveform bars). No external picture file is loaded.
    fn icon_pixmap() -> Vec<(i32, i32, Vec<u8>)> {
        let mut px = Vec::with_capacity(32 * 32 * 4);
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
                let mut argb = [0xFFu8, 0x0A, 0x0A, 0x0A];
                let r = (dx * dx + dy * dy).sqrt();
                if (9.0..=12.6).contains(&r) {
                    argb = [0xFF, 0x2C, 0xD6, 0x44];
                }
                if r < 7.5
                    && ((x >= 10 && x <= 11 && y >= 11 && y <= 20)
                        || (x >= 15 && x <= 16 && y >= 9 && y <= 22)
                        || (x >= 20 && x <= 21 && y >= 12 && y <= 19))
                {
                    argb = [0xFF, 0x2C, 0xD6, 0x44];
                }
                if transparent {
                    argb = [0, 0, 0, 0];
                }
                px.extend_from_slice(&argb);
            }
        }
        vec![(32, 32, px)]
    }

    struct Sni;

    #[zbus::interface(name = "org.kde.StatusNotifierItem")]
    impl Sni {
        #[zbus(property)]
        fn category(&self) -> String {
            "ApplicationStatus".into()
        }
        #[zbus(property)]
        fn id(&self) -> String {
            "synapsis".into()
        }
        #[zbus(property)]
        fn title(&self) -> String {
            "Synapsis".into()
        }
        #[zbus(property)]
        fn status(&self) -> String {
            "Active".into()
        }
        #[zbus(property)]
        fn item_is_menu(&self) -> bool {
            false
        }
        #[zbus(property)]
        fn menu(&self) -> OwnedObjectPath {
            ObjectPath::from_static_str_unchecked(MENU_PATH).into()
        }
        #[zbus(property)]
        fn icon_name(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
            icon_pixmap()
        }
        #[zbus(property)]
        fn attention_icon_name(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn attention_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
            Vec::new()
        }
        #[zbus(property)]
        fn overlay_icon_name(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn overlay_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
            Vec::new()
        }
        #[zbus(property)]
        fn tool_tip(&self) -> (String, Vec<(i32, i32, Vec<u8>)>, String, String) {
            ("Synapsis".into(), Vec::new(), "Synapsis".into(), String::new())
        }
        fn activate(&self, _x: i32, _y: i32) {
            send_event(TrayEvent::Open);
        }
        fn secondary_activate(&self, _x: i32, _y: i32) {}
        fn context_menu(&self, _x: i32, _y: i32) {}
        fn scroll(&self, _delta: i32, _orientation: String) {}
    }

    struct Menu;

    fn label_props(label: &str) -> HashMap<String, Value<'static>> {
        let mut m: HashMap<String, Value<'static>> = HashMap::new();
        m.insert("label".into(), Value::new(label.to_string()));
        m.insert("enabled".into(), Value::new(true));
        m.insert("visible".into(), Value::new(true));
        m.insert("type".into(), Value::new("standard".to_string()));
        m
    }

    fn leaf(id: i32, label: &str) -> Value<'static> {
        Value::new((id, label_props(label), Vec::<Value<'static>>::new()))
    }

    fn root_layout() -> Value<'static> {
        let mut root: HashMap<String, Value<'static>> = HashMap::new();
        root.insert("children-display".into(), Value::new("submenu".to_string()));
        root.insert("visible".into(), Value::new(true));
        let children = vec![
            leaf(ITEM_OPEN, "Open Synapsis"),
            leaf(ITEM_CHECK, "Check For Updates"),
            leaf(ITEM_EXIT, "Exit Synapsis"),
        ];
        Value::new((0i32, root, children))
    }

    fn item_layout(id: i32) -> Option<Value<'static>> {
        match id {
            ITEM_OPEN => Some(leaf(ITEM_OPEN, "Open Synapsis")),
            ITEM_CHECK => Some(leaf(ITEM_CHECK, "Check For Updates")),
            ITEM_EXIT => Some(leaf(ITEM_EXIT, "Exit Synapsis")),
            _ => None,
        }
    }

    #[zbus::interface(name = "com.canonical.dbusmenu")]
    impl Menu {
        fn get_layout(
            &self,
            parent_id: i32,
            _recursion_depth: i32,
            _property_names: Vec<String>,
        ) -> (u32, Value<'static>) {
            let node = if parent_id == 0 { root_layout() } else { item_layout(parent_id).unwrap_or_else(root_layout) };
            (1, node)
        }
        fn get_group_properties(
            &self,
            ids: Vec<i32>,
            property_names: Vec<String>,
        ) -> Vec<(i32, HashMap<String, Value<'static>>)> {
            let all: Vec<(i32, HashMap<String, Value<'static>>)> = vec![
                (ITEM_OPEN, label_props("Open Synapsis")),
                (ITEM_CHECK, label_props("Check For Updates")),
                (ITEM_EXIT, label_props("Exit Synapsis")),
            ];
            let mut out = Vec::new();
            for (id, mut props) in all {
                if !ids.is_empty() && !ids.contains(&id) {
                    continue;
                }
                if !property_names.is_empty() {
                    props.retain(|k, _| property_names.contains(k));
                }
                out.push((id, props));
            }
            out
        }
        fn get_property(&self, id: i32, name: String) -> Value<'static> {
            let props = match id {
                ITEM_OPEN => label_props("Open Synapsis"),
                ITEM_CHECK => label_props("Check For Updates"),
                ITEM_EXIT => label_props("Exit Synapsis"),
                _ => HashMap::new(),
            };
            props.get(&name).cloned().unwrap_or_else(|| Value::new(String::new()))
        }
        fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
            if event_id != "clicked" {
                return;
            }
            match id {
                ITEM_OPEN => send_event(TrayEvent::Open),
                ITEM_CHECK => send_event(TrayEvent::CheckUpdates),
                ITEM_EXIT => send_event(TrayEvent::Exit),
                _ => {}
            }
        }
        fn about_to_show(&self, _id: i32) -> bool {
            false
        }
        fn about_to_show_group(&self, _ids: Vec<i32>) -> Vec<i32> {
            Vec::new()
        }
        #[zbus(property)]
        fn version(&self) -> u32 {
            3
        }
        #[zbus(property)]
        fn status(&self) -> String {
            "normal".into()
        }
        #[zbus(property)]
        fn text_direction(&self) -> String {
            "ltr".into()
        }
        #[zbus(property)]
        fn icon_theme_path(&self) -> Vec<String> {
            Vec::new()
        }
    }

    /// Ask the running instance (another process, or this one) to open its main window.
    /// Calls the tray item's Activate method on the session bus. Returns false when no
    /// Synapsis tray item owns the bus name yet.
    pub fn signal_existing_open() -> bool {
        let Ok(conn) = zbus::blocking::Connection::session() else { return false };
        conn.call_method(
            Some(TRAY_SERVICE),
            SNI_PATH,
            Some("org.kde.StatusNotifierItem"),
            "Activate",
            &(0i32, 0i32),
        )
        .is_ok()
    }

    pub fn spawn_tray(ctx: eframe::egui::Context) -> Result<Receiver<TrayEvent>, String> {
        let (tx, rx) = mpsc::channel::<TrayEvent>();
        if let Ok(mut guard) = TRAY_TX.lock() {
            *guard = Some(tx);
        }
        if let Ok(mut guard) = TRAY_WAKE.lock() {
            *guard = Some(ctx);
        }
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        thread::Builder::new()
            .name("synapsis-tray".into())
            .spawn(move || {
                let _ = crate::crash::guard_background("tray thread", (), move || {
                    let ready = ready_tx.clone();
                    let conn = match zbus::blocking::connection::Builder::session()
                        .and_then(|b| b.serve_at(SNI_PATH, Sni))
                        .and_then(|b| b.serve_at(MENU_PATH, Menu))
                        .and_then(|b| b.name(TRAY_SERVICE))
                        .and_then(|b| b.build())
                    {
                        Ok(c) => c,
                        Err(e) => {
                            let _ = ready.send(Err(format!("StatusNotifier tray icon is not available on the session bus ({e})")));
                            return;
                        }
                    };
                    // Register with the StatusNotifierWatcher (KDE Plasma, GNOME AppIndicator
                    // extension, Xfce, Cinnamon, ...). Without a watcher no tray icon can show.
                    let reg = conn.call_method(
                        Some("org.kde.StatusNotifierWatcher"),
                        "/StatusNotifierWatcher",
                        Some("org.kde.StatusNotifierWatcher"),
                        "RegisterStatusNotifierItem",
                        &(TRAY_SERVICE),
                    );
                    if let Err(e) = reg {
                        let _ = ready.send(Err(format!("no StatusNotifierWatcher on the session bus ({e})")));
                        return;
                    }
                    let _ = ready.send(Ok(()));
                    // The zbus executor thread serves the interfaces; keep this thread and the
                    // connection alive until the process exits.
                    loop {
                        thread::sleep(Duration::from_secs(3600));
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(rx),
            Ok(Err(err)) => Err(err),
            Err(_) => Err("tray icon did not start in time".into()),
        }
    }

    // -----------------------------------------------------------------------
    // Autostart: ~/.config/autostart/synapsis.desktop with --startup
    // -----------------------------------------------------------------------

    const DESKTOP_NAME: &str = "synapsis.desktop";

    fn autostart_dir() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart"))
    }

    fn autostart_file() -> Option<std::path::PathBuf> {
        autostart_dir().map(|d| d.join(DESKTOP_NAME))
    }

    /// Executable an autostart launch must use: the running AppImage when there is one
    /// (APPIMAGE), otherwise this executable.
    fn launch_target() -> Result<String, String> {
        if let Ok(appimage) = std::env::var("APPIMAGE") {
            let p = std::path::PathBuf::from(appimage.trim());
            if !appimage.trim().is_empty() && p.is_file() {
                return Ok(p.canonicalize().unwrap_or(p).display().to_string());
            }
        }
        std::env::current_exe().map(|p| p.display().to_string()).map_err(|e| format!("could not find the Synapsis executable path: {e}"))
    }

    fn desktop_quote(path: &str) -> String {
        if path.chars().any(|c| c.is_whitespace() || c == '\'' || c == '"' || c == '\\') {
            format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
        } else {
            path.to_string()
        }
    }

    fn read_desktop() -> Option<String> {
        std::fs::read_to_string(autostart_file()?).ok()
    }

    fn exec_line(text: &str) -> Option<String> {
        text.lines().find_map(|l| l.strip_prefix("Exec=").map(|v| v.trim().to_string()))
    }

    fn exec_target_matches_own(exec: &str) -> bool {
        let own = launch_target().unwrap_or_default();
        if own.is_empty() {
            return false;
        }
        let quote_own = desktop_quote(&own);
        let lower = exec.to_ascii_lowercase();
        lower.contains(&quote_own.to_ascii_lowercase()) || lower.contains(&own.to_ascii_lowercase())
    }

    fn exec_has_startup(exec: &str) -> bool {
        exec.split_whitespace().any(|a| a.trim_matches('"') == "--startup")
    }

    /// True when the single autostart entry exists and points at this Synapsis.
    pub fn autostart_registered() -> bool {
        read_desktop()
            .and_then(|t| exec_line(&t))
            .map(|e| exec_target_matches_own(&e))
            .unwrap_or(false)
    }

    /// Write or remove ~/.config/autostart/synapsis.desktop. The entry always passes
    /// --startup, so only a login launch can use the hidden-tray option.
    pub fn apply_autostart(enabled: bool) -> Result<(), String> {
        let Some(file) = autostart_file() else {
            return Err("HOME or XDG_CONFIG_HOME is not set, so the autostart folder is not known".into());
        };
        if !enabled {
            match std::fs::remove_file(&file) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(format!("cannot remove {}: {e}", file.display())),
            }
        }
        let target = launch_target()?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=Synapsis\nComment=Synapsis control studio\nExec={} --startup\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            desktop_quote(&target)
        );
        std::fs::write(&file, body).map_err(|e| format!("cannot write {}: {e}", file.display()))
    }

    /// When autostart is ON and the entry already points at this app but has no --startup,
    /// rewrite that one entry with --startup. Returns true when the file was updated.
    pub fn ensure_startup_flag(enabled: bool) -> Result<bool, String> {
        if !enabled {
            return Ok(false);
        }
        let Some(exec) = read_desktop().and_then(|t| exec_line(&t)) else { return Ok(false) };
        if !exec_target_matches_own(&exec) || exec_has_startup(&exec) {
            return Ok(false);
        }
        apply_autostart(true)?;
        Ok(true)
    }

    /// X11/Wayland have no DWM cloak here; the UI falls back to hiding the viewport.
    pub fn set_main_window_cloaked(_cloaked: bool) -> bool {
        false
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
mod imp {
    use super::{Receiver, TrayEvent};
    pub fn spawn_tray(_ctx: eframe::egui::Context) -> Result<Receiver<TrayEvent>, String> {
        Err("tray is available on Windows and Linux only".into())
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
    pub fn request_open() {}
    pub fn take_open_request() -> bool {
        false
    }
    pub fn set_main_window_cloaked(_cloaked: bool) -> bool {
        false
    }
}

#[cfg(not(windows))]
pub use imp::{apply_autostart, autostart_registered, ensure_startup_flag, request_open, set_main_window_cloaked, signal_existing_open, spawn_tray, take_open_request};
