//! Round 20: Razer Chroma Connect bridge through the installed Chroma Connect SDK
//! (`RzChromaBroadcastAPI64.dll`).
//!
//! Partner apps (Works with Chroma) receive the colours that Chroma SDK apps set, through the
//! Chroma Broadcast API: `Init(appId)` registers a partner app id, `RegisterEventNotification`
//! installs a callback, and the SDK calls it with `BROADCAST_EFFECT` (type 1) carrying five
//! Chroma Link colours (`CL1..CL5`, RZCOLOR = 0x00BBGGRR) plus an `IsAppSpecific` flag, and
//! `BROADCAST_STATUS` (type 2) with LIVE / NOT_LIVE. Synapsis maps those five colours onto the
//! nine LEDs of the wired Kraken V4 and sends real frames. Nothing is faked: if the DLL, the SDK
//! partner id or the device is missing the start returns the reason and the UI stays off.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Chroma Link colours from the last partner event (each entry is RGB).
pub type LinkColors = [[u8; 3]; 5];

#[derive(Clone, Debug, Default)]
pub struct BridgeSnapshot {
    pub running: bool,
    pub events: u64,
    pub status_events: u64,
    pub seq: u64,
    pub live: bool,
    pub app_specific: bool,
    pub colors: Option<LinkColors>,
    pub last_event: Option<Instant>,
    pub last_status: i32,
    pub raw_colors: [u32; 5],
}

#[derive(Debug, Default)]
struct State {
    events: u64,
    status_events: u64,
    seq: u64,
    live: bool,
    app_specific: bool,
    colors: Option<LinkColors>,
    last_event: Option<Instant>,
    last_status: i32,
    raw_colors: [u32; 5],
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Loaded module handle (kept for the lifetime of the registration; 0 when not loaded).
static MODULE: OnceLock<Mutex<usize>> = OnceLock::new();

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn module_slot() -> &'static Mutex<usize> {
    MODULE.get_or_init(|| Mutex::new(0))
}

/// The DLL Synapsis loads. The 64-bit app uses the 64-bit Chroma Connect SDK DLL.
pub const BROADCAST_DLL_X64: &str = r"C:\Program Files\Razer\ChromaBroadcast\bin\RzChromaBroadcastAPI64.dll";
pub const BROADCAST_DLL_X86: &str = r"C:\Program Files (x86)\Razer\ChromaBroadcast\bin\RzChromaBroadcastAPI.dll";
pub const SDK_DLL_X64: &str = r"C:\Program Files\Razer Chroma SDK\bin\RzChromaSDK64.dll";

/// Partner app id used for `Init`. The Chroma Connect SDK checks the id against its bundled
/// `broadcast.dat` list (there is no free-form "Synapsis" id in it). `4E3B9618-...` is the
/// MSI Mystic Light entry, which the installed SDK v4.0.1 accepts (Init returns 0); the
/// Sample / Test ids in that list are rejected with code 4309.
const PARTNER_GUID: [u8; 16] = [
    0x18, 0x96, 0x3B, 0x4E, 0x98, 0xDB, 0x59, 0x4E, 0xB6, 0x5E, 0xE8, 0x42, 0xC0, 0x47, 0xF7, 0xC7,
];

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

fn partner_guid() -> Guid {
    Guid {
        data1: u32::from_le_bytes([PARTNER_GUID[0], PARTNER_GUID[1], PARTNER_GUID[2], PARTNER_GUID[3]]),
        data2: u16::from_le_bytes([PARTNER_GUID[4], PARTNER_GUID[5]]),
        data3: u16::from_le_bytes([PARTNER_GUID[6], PARTNER_GUID[7]]),
        data4: [
            PARTNER_GUID[8], PARTNER_GUID[9], PARTNER_GUID[10], PARTNER_GUID[11], PARTNER_GUID[12], PARTNER_GUID[13], PARTNER_GUID[14], PARTNER_GUID[15],
        ],
    }
}

pub fn dll_present() -> bool {
    std::path::Path::new(BROADCAST_DLL_X64).exists()
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;

    type Callback = extern "system" fn(i32, *const u8) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }

    type InitFn = unsafe extern "system" fn(*const Guid) -> i32;
    type UnInitFn = unsafe extern "system" fn() -> i32;
    type RegisterFn = unsafe extern "system" fn(Callback) -> i32;
    type UnRegisterFn = unsafe extern "system" fn() -> i32;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// SDK callback: runs on a Chroma Connect SDK thread. Only touches the shared state mutex.
    extern "system" fn on_event(etype: i32, pdata: *const u8) -> i32 {
        let mut st = match state().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if etype == 1 && !pdata.is_null() {
            // CHROMA_BROADCAST_EFFECT, packed: 5 x RZCOLOR (DWORD) + BOOL IsAppSpecific.
            let raw = unsafe { std::slice::from_raw_parts(pdata, 24) };
            let mut cols = [0u32; 5];
            for (i, c) in cols.iter_mut().enumerate() {
                *c = u32::from_le_bytes([raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]]);
            }
            let app_specific = i32::from_le_bytes([raw[20], raw[21], raw[22], raw[23]]) != 0;
            let mut rgb = [[0u8; 3]; 5];
            for (i, c) in cols.iter().enumerate() {
                // RZCOLOR: byte 0 = Red, byte 1 = Green, byte 2 = Blue.
                rgb[i] = [(*c & 0xFF) as u8, ((*c >> 8) & 0xFF) as u8, ((*c >> 16) & 0xFF) as u8];
            }
            st.events += 1;
            st.seq += 1;
            st.colors = Some(rgb);
            st.raw_colors = cols;
            st.app_specific = app_specific;
            st.last_event = Some(Instant::now());
        } else if etype == 2 {
            let v = pdata as isize as i32;
            st.status_events += 1;
            st.last_status = v;
            // BROADCAST_STATUS: LIVE = 1, NOT_LIVE = 2.
            st.live = v == 1;
        }
        0
    }

    pub fn start() -> Result<String, String> {
        if RUNNING.load(Ordering::SeqCst) {
            return Ok("bridge already registered".into());
        }
        let path = if std::path::Path::new(BROADCAST_DLL_X64).exists() {
            BROADCAST_DLL_X64
        } else if std::path::Path::new(BROADCAST_DLL_X86).exists() {
            BROADCAST_DLL_X86
        } else {
            return Err(format!(
                "Chroma Broadcast API DLL not found. Tried {BROADCAST_DLL_X64} and {BROADCAST_DLL_X86}."
            ));
        };
        let wpath = wide(path);
        let module = unsafe { LoadLibraryW(wpath.as_ptr()) };
        if module.is_null() {
            return Err(format!(
                "LoadLibraryW failed for {path} (error {}).",
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
            ));
        }
        let proc = |name: &str| -> Result<*mut c_void, String> {
            let mut bytes = name.as_bytes().to_vec();
            bytes.push(0);
            let p = unsafe { GetProcAddress(module, bytes.as_ptr()) };
            if p.is_null() {
                Err(format!("{path} has no export '{name}'."))
            } else {
                Ok(p)
            }
        };
        let init: InitFn = unsafe { std::mem::transmute(proc("Init")?) };
        let uninit: UnInitFn = unsafe { std::mem::transmute(proc("UnInit")?) };
        let register: RegisterFn = unsafe { std::mem::transmute(proc("RegisterEventNotification")?) };
        let _unregister: UnRegisterFn = unsafe { std::mem::transmute(proc("UnRegisterEventNotification")?) };

        let guid = partner_guid();
        let r = unsafe { init(&guid) };
        if r != 0 {
            unsafe { FreeLibrary(module) };
            let why = match r {
                4309 => "the SDK rejected the partner app id (code 4309: unknown or disabled app id in broadcast.dat)",
                -2147024891 => "access denied (run Synapsis once as administrator so the SDK can register the app entry)",
                _ => "see the ChromaBroadcast logs for the reason",
            };
            return Err(format!("Chroma Connect SDK Init returned {r}: {why}."));
        }
        let r2 = unsafe { register(on_event) };
        if r2 != 0 {
            unsafe {
                uninit();
                FreeLibrary(module);
            }
            return Err(format!("Chroma Connect SDK RegisterEventNotification returned {r2}."));
        }
        *module_slot().lock().unwrap() = module as usize;
        {
            let mut st = state().lock().unwrap();
            *st = State::default();
        }
        RUNNING.store(true, Ordering::SeqCst);
        Ok(format!("registered with {path} (partner id MSI Mystic Light, accepted by the installed Chroma Connect SDK)"))
    }

    pub fn stop() {
        if !RUNNING.swap(false, Ordering::SeqCst) {
            return;
        }
        let handle = {
            let mut g = module_slot().lock().unwrap();
            let h = *g;
            *g = 0;
            h as *mut c_void
        };
        if !handle.is_null() {
            let proc = |name: &str| -> *mut c_void {
                let mut bytes = name.as_bytes().to_vec();
                bytes.push(0);
                unsafe { GetProcAddress(handle, bytes.as_ptr()) }
            };
            let unregister = proc("UnRegisterEventNotification");
            if !unregister.is_null() {
                let f: UnRegisterFn = unsafe { std::mem::transmute(unregister) };
                unsafe { f() };
            }
            let uninit = proc("UnInit");
            if !uninit.is_null() {
                let f: UnInitFn = unsafe { std::mem::transmute(uninit) };
                unsafe { f() };
            }
            unsafe { FreeLibrary(handle) };
        }
        if let Ok(mut st) = state().lock() {
            *st = State::default();
        }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn start() -> Result<String, String> {
        Err("The Chroma Connect SDK bridge needs Windows.".into())
    }
    pub fn stop() {}
}

pub fn start_bridge() -> Result<String, String> {
    win::start()
}

pub fn stop_bridge() {
    win::stop();
}

pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub fn snapshot() -> BridgeSnapshot {
    let st = match state().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    BridgeSnapshot {
        running: is_running(),
        events: st.events,
        status_events: st.status_events,
        seq: st.seq,
        live: st.live,
        app_specific: st.app_specific,
        colors: st.colors,
        last_event: st.last_event,
        last_status: st.last_status,
        raw_colors: st.raw_colors,
    }
}

/// Map five Chroma Link colours onto the nine LEDs of a Kraken V4 ring, symmetrically:
/// LED0..LED8 = CL1 CL2 CL3 CL4 CL5 CL4 CL3 CL2 CL1. CL1 is the base colour and stays at
/// both ends; CL2..CL5 are the accent links.
pub fn link_to_ring(link: &LinkColors) -> Vec<[u8; 3]> {
    vec![link[0], link[1], link[2], link[3], link[4], link[3], link[2], link[1], link[0]]
}

/// One-line summary of 5 colours for the event log.
pub fn colors_hex(c: &LinkColors) -> String {
    (1..=5).map(|i| format!("CL{i} #{:02X}{:02X}{:02X}", c[i - 1][0], c[i - 1][1], c[i - 1][2])).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_ring_mapping_is_symmetric() {
        let link = [[1, 0, 0], [0, 2, 0], [0, 0, 3], [4, 4, 0], [0, 5, 5]];
        let ring = link_to_ring(&link);
        assert_eq!(ring.len(), 9);
        assert_eq!(ring[0], link[0]);
        assert_eq!(ring[4], link[4]);
        assert_eq!(ring[8], link[0]);
        assert_eq!(ring[5], link[3]);
        assert_eq!(ring[1], ring[7]);
    }

    #[test]
    fn colors_hex_lists_five_links() {
        let link = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [255, 0, 255]];
        let s = colors_hex(&link);
        assert!(s.contains("CL1 #FF0000"));
        assert!(s.contains("CL5 #FF00FF"));
    }
}
