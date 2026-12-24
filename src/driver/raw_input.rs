//! Read-only raw input listener for Color On Key Press and Color On Click.
//!
//! The keyboard and mouse firmware cannot react to key or button presses for their lighting,
//! so Synapsis listens for the input events itself. On Windows a hidden window on its own
//! thread registers for raw keyboard and raw mouse input with `RIDEV_INPUTSINK`: Windows
//! delivers `WM_INPUT` also while another app is in front and while the Synapsis window is
//! hidden in the tray. The listener only reads the events. It never blocks, suppresses,
//! delays or injects input, so typing and games are not affected. It runs only while one of
//! the two Color On ... switches is on; with both off no listener thread exists.

use std::sync::Arc;

/// One input change reported by the listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawEvent {
    /// A keyboard key changed state. `scan` is the PS/2 set 1 make code, `e0` is the
    /// extended prefix (arrows, right Ctrl/Alt, keypad Enter, ...), `e1` is the Pause prefix.
    Key { scan: u16, e0: bool, e1: bool, down: bool },
    /// A mouse button changed state: 0 = left, 1 = right, 2 = middle, 3 = back (X1),
    /// 4 = forward (X2).
    MouseButton { button: u8, down: bool },
}

pub type Sink = Arc<dyn Fn(RawEvent) + Send + Sync>;

/// Decode the RAWMOUSE button flag word into (button, down) changes. Bit pairs are
/// down/up for left, right, middle, back (X1) and forward (X2).
pub fn decode_button_flags(flags: u16) -> Vec<(u8, bool)> {
    const PAIRS: [(u16, u16, u8); 5] = [
        (0x0001, 0x0002, 0), // left
        (0x0004, 0x0008, 1), // right
        (0x0010, 0x0020, 2), // middle
        (0x0040, 0x0080, 3), // back / X1
        (0x0100, 0x0200, 4), // forward / X2
    ];
    let mut out = Vec::new();
    for (down_bit, up_bit, button) in PAIRS {
        if flags & down_bit != 0 {
            out.push((button, true));
        }
        if flags & up_bit != 0 {
            out.push((button, false));
        }
    }
    out
}

#[cfg(windows)]
mod imp {
    use super::{RawEvent, Sink};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread::JoinHandle;

    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, RegisterRawInputDevices, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
        RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW, PostQuitMessage,
        RegisterClassW, TranslateMessage, RI_KEY_BREAK, RI_KEY_E0, RI_KEY_E1, WNDCLASSW, WM_CLOSE, WM_DESTROY, WM_INPUT,
        WS_OVERLAPPED,
    };

    static SINK: Mutex<Option<Sink>> = Mutex::new(None);
    /// Hidden window handle of the running listener thread (0 when no listener runs).
    static WINDOW_HWND: AtomicIsize = AtomicIsize::new(0);

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn emit(event: RawEvent) {
        let sink = SINK.lock().ok().and_then(|g| g.clone());
        if let Some(sink) = sink {
            sink(event);
        }
    }

    unsafe fn handle_raw_input(lparam: LPARAM) {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(
            lparam as windows_sys::Win32::UI::Input::HRAWINPUT,
            RID_INPUT,
            &mut raw as *mut RAWINPUT as *mut core::ffi::c_void,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );
        if got == u32::MAX || got == 0 {
            return;
        }
        match raw.header.dwType {
            RIM_TYPEKEYBOARD => {
                let kb = raw.data.keyboard;
                // VKey 0xFF marks fake keys (for example the Shift pair that accompanies
                // Num Lock or Print Screen); they are not real key presses.
                if kb.VKey == 0xFF {
                    return;
                }
                let flags = kb.Flags as u32;
                let down = flags & RI_KEY_BREAK == 0;
                let e0 = flags & RI_KEY_E0 != 0;
                let e1 = flags & RI_KEY_E1 != 0;
                emit(RawEvent::Key { scan: kb.MakeCode, e0, e1, down });
            }
            RIM_TYPEMOUSE => {
                let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
                for (button, down) in super::decode_button_flags(flags) {
                    emit(RawEvent::MouseButton { button, down });
                }
            }
            _ => {}
        }
    }

    unsafe extern "system" fn raw_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_INPUT => {
                handle_raw_input(lparam);
                // DefWindowProc performs the raw input cleanup; it does not block input.
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn run_window(ready: mpsc::Sender<Result<(), String>>) {
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class_name = wide("SynapsisRawInputWindow");
            let title = wide("Synapsis Raw Input");
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(raw_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
            // Hidden top-level window (no WS_VISIBLE, no taskbar button). RIDEV_INPUTSINK
            // delivers WM_INPUT to this window even when it is not in the foreground.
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
                null(),
            );
            if hwnd.is_null() {
                let _ = ready.send(Err(format!("CreateWindowExW failed (error {}).", GetLastError())));
                return;
            }
            let devices = [
                RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x06, // keyboard
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                },
                RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x02, // mouse
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                },
            ];
            if RegisterRawInputDevices(devices.as_ptr(), devices.len() as u32, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
                let err = GetLastError();
                DestroyWindow(hwnd);
                let _ = ready.send(Err(format!("RegisterRawInputDevices failed (error {err}).")));
                return;
            }
            WINDOW_HWND.store(hwnd as isize, Ordering::SeqCst);
            let _ = ready.send(Ok(()));
            let mut msg: windows_sys::Win32::UI::WindowsAndMessaging::MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            WINDOW_HWND.store(0, Ordering::SeqCst);
        }
    }

    /// Running raw input listener. Dropping it stops the listener thread.
    pub struct Listener {
        running: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Listener {
        pub fn start(sink: Sink) -> Result<Self, String> {
            {
                let mut guard = SINK.lock().map_err(|_| "Raw input sink lock failed.".to_string())?;
                *guard = Some(sink);
            }
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            let thread = std::thread::Builder::new()
                .name("synapsis-raw-input".into())
                .spawn(move || {
                    let result = crate::crash::guard("raw input thread", || run_window(ready_tx.clone()));
                    if let Err(msg) = result {
                        let _ = ready_tx.send(Err(format!("Raw input listener stopped: {msg}")));
                    }
                })
                .map_err(|e| format!("Raw input thread did not start: {e}"))?;
            match ready_rx.recv_timeout(std::time::Duration::from_millis(1500)) {
                Ok(Ok(())) => Ok(Self { running: Arc::new(AtomicBool::new(true)), thread: Some(thread) }),
                Ok(Err(err)) => {
                    if let Ok(mut guard) = SINK.lock() {
                        *guard = None;
                    }
                    let _ = thread.join();
                    Err(err)
                }
                Err(_) => {
                    // Timeout or thread ended early: clear the sink first so a late-starting
                    // window cannot deliver events, close the window if it exists, and wait a
                    // bounded time for the late thread to end and be joined (a window that
                    // appears during the wait is closed on the next look).
                    if let Ok(mut guard) = SINK.lock() {
                        *guard = None;
                    }
                    let mut thread = thread;
                    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(900);
                    loop {
                        let hwnd = WINDOW_HWND.swap(0, Ordering::SeqCst);
                        if hwnd != 0 {
                            unsafe { PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0) };
                        }
                        if thread.is_finished() {
                            let _ = thread.join();
                            break;
                        }
                        if std::time::Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err("The raw input listener did not answer in time.".into())
                }
            }
        }

        pub fn is_running(&self) -> bool {
            self.running.load(Ordering::Relaxed)
        }

        pub fn stop(&mut self) {
            if let Some(thread) = self.thread.take() {
                let hwnd = WINDOW_HWND.swap(0, Ordering::SeqCst);
                if hwnd != 0 {
                    unsafe { PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0) };
                }
                let _ = thread.join();
            }
            if let Ok(mut guard) = SINK.lock() {
                *guard = None;
            }
            self.running.store(false, Ordering::Relaxed);
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Sink;

    /// Linux raw input listener: the shared read-only evdev monitor feeds this sink with
    /// PS/2 scan-code keys and mouse buttons. The listener never grabs the devices.
    pub struct Listener {
        running: bool,
    }

    impl Listener {
        pub fn start(sink: Sink) -> Result<Self, String> {
            crate::driver::platform::start_input_monitor_checked()?;
            crate::driver::platform::set_raw_input_sink(Some(sink));
            Ok(Self { running: true })
        }
        pub fn is_running(&self) -> bool {
            self.running && crate::driver::platform::raw_input_sink_active()
        }
        pub fn stop(&mut self) {
            self.running = false;
            crate::driver::platform::set_raw_input_sink(None);
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
mod imp {
    use super::Sink;

    pub struct Listener;

    impl Listener {
        pub fn start(_sink: Sink) -> Result<Self, String> {
            Err("Raw input is available on Windows only.".into())
        }
        pub fn is_running(&self) -> bool {
            false
        }
        pub fn stop(&mut self) {}
    }
}

pub use imp::Listener;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_flags_decode_down_and_up_pairs() {
        assert_eq!(decode_button_flags(0), vec![]);
        assert_eq!(decode_button_flags(0x0001), vec![(0, true)]);
        assert_eq!(decode_button_flags(0x0002), vec![(0, false)]);
        assert_eq!(decode_button_flags(0x0008), vec![(1, false)]);
        assert_eq!(decode_button_flags(0x0010), vec![(2, true)]);
        assert_eq!(decode_button_flags(0x0080), vec![(3, false)]);
        assert_eq!(decode_button_flags(0x0300), vec![(4, true), (4, false)]);
    }
}
