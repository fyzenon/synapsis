//! Windows platform layer: read-only enumeration by default, HID writes only
//! through the guarded live transport, and SendInput for armed macro playback.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{addr_of_mut, null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant as StdInstant};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, INVALID_HANDLE_VALUE,
    LPARAM, LRESULT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, DBT_DEVICEARRIVAL,
    DBT_DEVICEREMOVECOMPLETE, DBT_DEVNODES_CHANGED, DBT_DEVTYP_DEVICEINTERFACE, DEVICE_NOTIFY_WINDOW_HANDLE,
    DEV_BROADCAST_DEVICEINTERFACE_W, FindWindowW, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterDeviceNotificationW, SendMessageW, SetWindowLongPtrW, TranslateMessage, UnregisterDeviceNotification,
    GWLP_USERDATA, MSG, WM_CLOSE, WM_DEVICECHANGE, WM_DESTROY, WM_SETTINGCHANGE, WNDCLASSW,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcess, GetProcessHandleCount, WaitForSingleObject};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const RAZER_VENDOR_ID: u16 = 0x1532;
pub const LIVE_TRANSPORT_SUPPORTED: bool = true;

/// Current process handle count, used by the live handle-loop check to detect leaks.
pub fn process_handle_count() -> Option<u32> {
    let mut count: u32 = 0;
    let ok = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) };
    if ok != 0 { Some(count) } else { None }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HidInterface {
    pub device_path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub version: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HidCaps {
    pub usage_page: u16,
    pub usage: u16,
    pub input_report_len: u16,
    pub output_report_len: u16,
    pub feature_report_len: u16,
    pub buttons: u16,
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub name: String,
    pub pid: u32,
}

/// A running Razer app that may interfere with Synapsis (Synapse, Chroma or Cortex).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RazerAppProcess {
    pub label: &'static str,
    pub name: String,
    pub pid: u32,
    pub exe: String,
}

/// A running third-party app that controls lighting through the Razer Chroma SDK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromaSdkApp {
    pub name: String,
    pub pid: u32,
    pub exe: String,
}

/// Razer GUI app process names. Services (`*Service.exe`) are not listed, so Close App(s)
/// closes apps only and never stops Razer services.
const RAZER_APP_NAMES: &[(&str, &str)] = &[
    ("razerappengine.exe", "Razer Synapse"),
    ("razer synapse.exe", "Razer Synapse"),
    ("razersynapse.exe", "Razer Synapse"),
    ("razer synapse 3.exe", "Razer Synapse"),
    ("synapse.exe", "Razer Synapse"),
    ("razer central.exe", "Razer Synapse"),
    ("razerchroma.exe", "Razer Chroma"),
    ("razorchroma.exe", "Razer Chroma"),
    ("razer chroma.exe", "Razer Chroma"),
    ("chroma.exe", "Razer Chroma"),
    ("razerchromastudio.exe", "Razer Chroma"),
    ("razercortex.exe", "Razer Cortex"),
    ("cortexlauncher.exe", "Razer Cortex"),
    ("razercortex.shell.exe", "Razer Cortex"),
    ("razercortexboosthelper.exe", "Razer Cortex"),
    ("razergamebooster.exe", "Razer Cortex"),
];

fn process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn process_module_names(pid: u32) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return names;
        }
        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        if Module32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = wide_to_string(entry.szModule.as_ptr(), 256).to_ascii_lowercase();
                if !name.is_empty() {
                    names.push(name);
                }
                if Module32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    names
}

fn xml_title(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<title>")? + 7;
    let end_rel = lower[start..].find("</title>")?;
    let title = text[start..start + end_rel].trim();
    if title.is_empty() { None } else { Some(title.to_string()) }
}

/// Detect running Razer Synapse, Razer Chroma and Razer Cortex app processes. Read-only.
pub fn detect_razer_apps() -> Vec<RazerAppProcess> {
    let mut out = Vec::new();
    for proc in list_processes() {
        let name = proc.name.to_ascii_lowercase();
        if let Some((_, label)) = RAZER_APP_NAMES.iter().find(|(n, _)| *n == name) {
            out.push(RazerAppProcess {
                label,
                name: proc.name.clone(),
                pid: proc.pid,
                exe: process_image_path(proc.pid).unwrap_or_default(),
            });
        }
    }
    out.sort_by_key(|a| (a.label, a.pid));
    out
}

/// Close the detected Razer app processes. Called only from the warning's Close App(s) button.
/// Razer services are not touched. Returns the labels that were closed.
pub fn close_razer_apps() -> Result<Vec<String>, String> {
    let apps = detect_razer_apps();
    let mut closed = Vec::new();
    let mut denied = Vec::new();
    for app in &apps {
        let mut ok = false;
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, app.pid);
            if !h.is_null() {
                ok = TerminateProcess(h, 1) != 0;
                CloseHandle(h);
            }
        }
        if ok {
            closed.push(format!("{} ({} {})", app.label, app.name, app.pid));
        } else {
            denied.push(format!("{} ({} {})", app.label, app.name, app.pid));
        }
    }
    if closed.is_empty() && denied.is_empty() {
        return Ok(closed);
    }
    if !denied.is_empty() {
        return Err(format!("Could not close: {}.", denied.join(", ")));
    }
    Ok(closed)
}

/// Detect running third-party apps that control lighting through the Razer Chroma SDK.
/// A process counts when it has a Chroma SDK module loaded (for example `RzChromaSDK64.dll`,
/// `ledextensions64.dll`) or when its executable folder holds the SDK's `ChromaAppInfo.xml`.
/// Wallpaper Engine runs from a `bin` folder, so its `ledextensions` / `RzChromaSDK64` module
/// must be loaded for it to count. The display name comes from `ChromaAppInfo.xml`.
pub fn detect_chroma_sdk_apps() -> Vec<ChromaSdkApp> {
    let mut out = Vec::new();
    let own_pid = std::process::id();
    for proc in list_processes() {
        if proc.pid == own_pid || proc.pid == 0 {
            continue;
        }
        let exe = match process_image_path(proc.pid) {
            Some(p) if !p.is_empty() => p,
            _ => continue,
        };
        let exe_path = std::path::Path::new(&exe);
        let exe_dir = exe_path.parent();
        let parent_dir = exe_dir.and_then(|d| d.parent());
        let same_xml = exe_dir.map(|d| d.join("ChromaAppInfo.xml")).filter(|p| p.exists());
        let parent_xml = parent_dir.map(|d| d.join("ChromaAppInfo.xml")).filter(|p| p.exists());
        let modules = process_module_names(proc.pid);
        let has_chroma_module = modules.iter().any(|m| {
            m.contains("rzchroma") || m.contains("chromasdk") || m.contains("ledextensions")
        });
        let exe_name = proc.name.to_ascii_lowercase();
        let is_wallpaper_engine = exe_name.starts_with("wallpaper");
        let controlling = if is_wallpaper_engine {
            has_chroma_module && (same_xml.is_some() || parent_xml.is_some())
        } else {
            has_chroma_module || same_xml.is_some()
        };
        if !controlling {
            continue;
        }
        let title = same_xml
            .as_ref()
            .and_then(|p| xml_title(p))
            .or_else(|| parent_xml.as_ref().and_then(|p| xml_title(p)))
            .or_else(|| exe_path.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| proc.name.clone());
        out.push(ChromaSdkApp { name: title, pid: proc.pid, exe });
    }
    out.sort_by_key(|a| (a.name.to_ascii_lowercase(), a.pid));
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

unsafe fn wide_to_string(ptr: *const u16, max_units: usize) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < max_units && *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

unsafe fn registry_string(hdev: HDEVINFO, info: *const SP_DEVINFO_DATA, property: SETUP_DI_REGISTRY_PROPERTY) -> String {
    let mut kind = 0u32;
    let mut buf = vec![0u16; 512];
    let ok = SetupDiGetDeviceRegistryPropertyW(
        hdev,
        info,
        property,
        &mut kind,
        buf.as_mut_ptr() as *mut u8,
        (buf.len() * 2) as u32,
        null_mut(),
    );
    if ok == 0 {
        return String::new();
    }
    wide_to_string(buf.as_ptr(), buf.len())
}

fn parse_hex_after(text: &str, needle: &str) -> Option<u16> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find(needle)?;
    let rest = &lower[idx + needle.len()..];
    let hex: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).take(4).collect();
    if hex.len() != 4 {
        return None;
    }
    u16::from_str_radix(&hex, 16).ok()
}

fn parse_vid_pid(text: &str) -> (u16, u16) {
    let vid = parse_hex_after(text, "vid_").or_else(|| parse_hex_after(text, "vid&")).unwrap_or(0);
    let pid = parse_hex_after(text, "pid_").or_else(|| parse_hex_after(text, "pid&")).unwrap_or(0);
    (vid, pid)
}

/// Enumerate present HID interfaces with SetupAPI only. This function does not
/// open device handles, so it cannot disturb audio or running games.
pub fn scan_hid_interfaces() -> Result<Vec<HidInterface>, String> {
    // Check hook, not a feature: SYNAPSIS_HID_SNAPSHOT makes HID scans read a JSON snapshot
    // file instead of SetupAPI, so attach/detach can be exercised without unplugging hardware.
    if let Some(result) = hid_snapshot_override() {
        return result;
    }
    unsafe {
        let hdev = SetupDiGetClassDevsW(
            &GUID_DEVINTERFACE_HID,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if hdev == 0 || hdev == -1 {
            return Err(format!("SetupDiGetClassDevsW failed (error {}).", GetLastError()));
        }
        let mut out = Vec::new();
        let mut index = 0u32;
        loop {
            let mut iface = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                InterfaceClassGuid: GUID_DEVINTERFACE_HID,
                Flags: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInterfaces(hdev, null(), &GUID_DEVINTERFACE_HID, index, &mut iface) == 0 {
                break;
            }
            index += 1;
            let mut needed = 0u32;
            SetupDiGetDeviceInterfaceDetailW(hdev, &iface, null_mut(), 0, &mut needed, null_mut());
            if needed == 0 {
                continue;
            }
            let mut buffer: Vec<u8> = vec![0; needed as usize + 8];
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ClassGuid: GUID_DEVINTERFACE_HID,
                DevInst: 0,
                Reserved: 0,
            };
            if SetupDiGetDeviceInterfaceDetailW(hdev, &iface, detail, needed, null_mut(), &mut info) == 0 {
                continue;
            }
            let path = wide_to_string(addr_of_mut!((*detail).DevicePath) as *const u16, 1024);
            if path.is_empty() {
                continue;
            }

            let friendly = registry_string(hdev, &info, SPDRP_FRIENDLYNAME);
            let desc = registry_string(hdev, &info, SPDRP_DEVICEDESC);
            let manufacturer = registry_string(hdev, &info, SPDRP_MFG);
            let hardware_ids = registry_string(hdev, &info, SPDRP_HARDWAREID);
            let (mut vid, mut pid) = parse_vid_pid(&hardware_ids);
            if vid == 0 && pid == 0 {
                let (v, p) = parse_vid_pid(&path);
                vid = v;
                pid = p;
            }
            let product = if !friendly.is_empty() { friendly } else { desc };
            // Hardware IDs are multi-string; keep it short for display.
            let serial = hardware_ids.split('\0').next().unwrap_or("").to_string();
            out.push(HidInterface {
                device_path: path,
                vendor_id: vid,
                product_id: pid,
                version: 0,
                usage_page: 0,
                usage: 0,
                product,
                manufacturer,
                serial,
                input_report_len: 0,
                output_report_len: 0,
                feature_report_len: 0,
            });
        }
        SetupDiDestroyDeviceInfoList(hdev);
        out.sort_by(|a, b| {
            (a.vendor_id, a.product_id, &a.device_path).cmp(&(b.vendor_id, b.product_id, &b.device_path))
        });
        Ok(out)
    }
}

fn hid_snapshot_override() -> Option<Result<Vec<HidInterface>, String>> {
    let raw = std::env::var("SYNAPSIS_HID_SNAPSHOT").ok()?;
    let raw = raw.trim().to_string();
    if raw.is_empty() {
        return None;
    }
    let path = std::path::PathBuf::from(&raw);
    Some((|| {
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("SYNAPSIS_HID_SNAPSHOT file '{}' could not be read: {e}", path.display()))?;
        let mut list: Vec<HidInterface> = serde_json::from_str(&text)
            .map_err(|e| format!("SYNAPSIS_HID_SNAPSHOT file '{}' is not a HID interface snapshot: {e}", path.display()))?;
        list.sort_by(|a, b| {
            (a.vendor_id, a.product_id, &a.device_path).cmp(&(b.vendor_id, b.product_id, &b.device_path))
        });
        Ok(list)
    })())
}

/// Read HID report caps through a zero-access metadata handle. No report is
/// read or written; this only reads the parsed report descriptor.
pub fn hid_caps(device_path: &str) -> Option<HidCaps> {
    let wide: Vec<u16> = device_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateFileW(wide.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        let mut preparsed: PHIDP_PREPARSED_DATA = 0;
        let mut result = None;
        if HidD_GetPreparsedData(handle, &mut preparsed) != 0 {
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            if HidP_GetCaps(preparsed, &mut caps) == HIDP_STATUS_SUCCESS {
                result = Some(HidCaps {
                    usage_page: caps.UsagePage,
                    usage: caps.Usage,
                    input_report_len: caps.InputReportByteLength,
                    output_report_len: caps.OutputReportByteLength,
                    feature_report_len: caps.FeatureReportByteLength,
                    buttons: 0,
                });
            }
            HidD_FreePreparsedData(preparsed);
        }
        CloseHandle(handle);
        result
    }
}

/// Real product string from the HID descriptor (zero-access handle, read-only).
pub fn hid_product_name(device_path: &str) -> Option<String> {
    let wide: Vec<u16> = device_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateFileW(wide.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 256];
        let ok = HidD_GetProductString(handle, buf.as_mut_ptr() as *mut c_void, (buf.len() * 2) as u32);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let s = wide_to_string(buf.as_ptr(), buf.len()).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

fn open_verified_rw(device_path: &str, allowed_vids: &[u16], label: &str) -> Result<windows_sys::Win32::Foundation::HANDLE, String> {
    let wide: Vec<u16> = device_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(format!("Could not open HID interface (error {}).", GetLastError()));
        }
        let mut attrs = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
        if HidD_GetAttributes(handle, &mut attrs) == 0 {
            CloseHandle(handle);
            return Err("HidD_GetAttributes failed.".into());
        }
        if !allowed_vids.contains(&attrs.VendorID) {
            CloseHandle(handle);
            return Err(format!("Refusing to write to an unsupported {label} HID device (VID 0x{:04X}).", attrs.VendorID));
        }
        Ok(handle)
    }
}

fn overlapped_write(handle: windows_sys::Win32::Foundation::HANDLE, buf: &[u8], timeout_ms: u32) -> Result<(), String> {
    unsafe {
        let event = CreateEventW(null(), 0, 0, null());
        if event.is_null() {
            return Err("Could not create HID wait event.".into());
        }
        let mut ov: OVERLAPPED = std::mem::zeroed();
        ov.hEvent = event;
        let mut written = 0u32;
        let ok = WriteFile(handle, buf.as_ptr(), buf.len() as u32, &mut written, &mut ov);
        let mut err = if ok == 0 { GetLastError() } else { 0 };
        if ok == 0 && err == ERROR_IO_PENDING {
            let wait = WaitForSingleObject(event, timeout_ms);
            if wait == WAIT_OBJECT_0 {
                if GetOverlappedResult(handle, &mut ov, &mut written, 0) != 0 { err = 0; } else { err = GetLastError(); }
            } else {
                windows_sys::Win32::System::IO::CancelIoEx(handle, &ov);
                CloseHandle(event);
                return Err("Timed out writing the HID output report.".into());
            }
        }
        CloseHandle(event);
        if err != 0 {
            return Err(format!("HID write failed (error {err})."));
        }
        Ok(())
    }
}

/// Send one 20-byte Logitech HID++ 2.0 long report (report ID 0x11) and read the reply.
/// Only Logitech vendor interfaces (VID 0x046D) are accepted.
pub fn logitech_hidpp_exchange(device_path: &str, request: &[u8; 20]) -> Result<[u8; 20], String> {
    let handle = open_verified_rw(device_path, &[0x046D], "Logitech")?;
    let res = (|| -> Result<[u8; 20], String> {
        overlapped_write(handle, request, 400)?;
        unsafe {
            for _ in 0..4 {
                let event = CreateEventW(null(), 0, 0, null());
                if event.is_null() {
                    return Err("Could not create HID wait event.".into());
                }
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let mut buf = [0u8; 20];
                let mut got = 0u32;
                let ok = ReadFile(handle, buf.as_mut_ptr(), 20, &mut got, &mut ov);
                if ok == 0 {
                    let err = GetLastError();
                    if err != ERROR_IO_PENDING {
                        CloseHandle(event);
                        return Err(format!("HID++ read failed (error {err})."));
                    }
                    let wait = WaitForSingleObject(event, 250);
                    if wait != WAIT_OBJECT_0 {
                        windows_sys::Win32::System::IO::CancelIoEx(handle, &ov);
                        CloseHandle(event);
                        return Err("No reply from the Logitech device (HID++ timeout).".into());
                    }
                    if GetOverlappedResult(handle, &mut ov, &mut got, 0) == 0 {
                        let err = GetLastError();
                        CloseHandle(event);
                        return Err(format!("HID++ read completion failed (error {err})."));
                    }
                }
                CloseHandle(event);
                if got as usize == 20 && buf[0] == 0x11 {
                    return Ok(buf);
                }
            }
            Err("The Logitech device did not send a HID++ long reply.".into())
        }
    })();
    unsafe { CloseHandle(handle) };
    res
}

/// Send one 64-byte EVision vendor report (report ID 0x04) to a RedDragon keyboard on the
/// FF1C vendor collection and wait for the matching 64-byte answer (same command and offset).
/// Only RedDragon vendor IDs and the FF1C vendor collection are accepted.
pub fn reddragon_hid_exchange(device_path: &str, request: &[u8; 64]) -> Result<[u8; 64], String> {
    const REDDRAGON_VENDOR_IDS: &[u16] = &[0x04D9, 0x0C45, 0x258A, 0x25A7, 0x320F, 0x3554];
    let caps = hid_caps(device_path).ok_or_else(|| "Could not read the HID caps of the RedDragon interface.".to_string())?;
    if caps.usage_page != 0xFF1C {
        return Err(format!("Refusing to send an EVision report to usage page 0x{:04X} (expected 0xFF1C).", caps.usage_page));
    }
    let handle = open_verified_rw(device_path, REDDRAGON_VENDOR_IDS, "RedDragon")?;
    let res = (|| -> Result<[u8; 64], String> {
        overlapped_write(handle, request, 500)?;
        unsafe {
            for _ in 0..8 {
                let event = CreateEventW(null(), 0, 0, null());
                if event.is_null() {
                    return Err("Could not create HID wait event.".into());
                }
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let mut buf = [0u8; 64];
                let mut got = 0u32;
                let ok = ReadFile(handle, buf.as_mut_ptr(), 64, &mut got, &mut ov);
                if ok == 0 {
                    let err = GetLastError();
                    if err != ERROR_IO_PENDING {
                        CloseHandle(event);
                        return Err(format!("RedDragon HID read failed (error {err})."));
                    }
                    let wait = WaitForSingleObject(event, 250);
                    if wait != WAIT_OBJECT_0 {
                        windows_sys::Win32::System::IO::CancelIoEx(handle, &ov);
                        WaitForSingleObject(event, 50);
                        CloseHandle(event);
                        return Err("No reply from the RedDragon keyboard (EVision timeout).".into());
                    }
                    if GetOverlappedResult(handle, &mut ov, &mut got, 0) == 0 {
                        let err = GetLastError();
                        CloseHandle(event);
                        return Err(format!("RedDragon HID read completion failed (error {err})."));
                    }
                }
                CloseHandle(event);
                if got as usize == 64
                    && buf[0] == 0x04
                    && buf[3] == request[3]
                    && buf[5] == request[5]
                    && buf[6] == request[6]
                {
                    return Ok(buf);
                }
            }
            Err("The RedDragon keyboard did not send a matching EVision reply.".into())
        }
    })();
    unsafe { CloseHandle(handle) };
    res
}

/// Write one standard HID output report to a device of an allowed vendor (RedDragon).
pub fn hid_send_output_report(device_path: &str, allowed_vids: &[u16], data: &[u8]) -> Result<(), String> {
    let handle = open_verified_rw(device_path, allowed_vids, "RedDragon")?;
    unsafe {
        let ok = HidD_SetOutputReport(handle, data.as_ptr() as *const c_void, data.len() as u32);
        CloseHandle(handle);
        if ok == 0 {
            return Err(format!("HidD_SetOutputReport failed (error {}).", GetLastError()));
        }
        Ok(())
    }
}

fn open_razer_rw_overlapped(device_path: &str) -> Result<windows_sys::Win32::Foundation::HANDLE, String> {
    let wide: Vec<u16> = device_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(format!("Could not open HID interface (error {}).", GetLastError()));
        }
        let mut attrs = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, VendorID: 0, ProductID: 0, VersionNumber: 0 };
        if HidD_GetAttributes(handle, &mut attrs) == 0 {
            CloseHandle(handle);
            return Err("HidD_GetAttributes failed.".into());
        }
        if attrs.VendorID != RAZER_VENDOR_ID && attrs.VendorID != 0x068E {
            CloseHandle(handle);
            return Err(format!("Refusing to write to non-Razer HID device (VID 0x{:04X}).", attrs.VendorID));
        }
        Ok(handle)
    }
}

fn overlapped_write_64(handle: windows_sys::Win32::Foundation::HANDLE, buf: &[u8; 64]) -> Result<(), String> {
    unsafe {
        let event = CreateEventW(null(), 0, 0, null());
        if event.is_null() {
            return Err("Could not create HID wait event.".into());
        }
        let mut ov: OVERLAPPED = std::mem::zeroed();
        ov.hEvent = event;
        let mut written = 0u32;
        let ok = WriteFile(handle, buf.as_ptr(), 64, &mut written, &mut ov);
        let mut err = if ok == 0 { GetLastError() } else { 0 };
        if ok == 0 && err == ERROR_IO_PENDING {
            let wait = WaitForSingleObject(event, 500);
            if wait == WAIT_OBJECT_0 {
                if GetOverlappedResult(handle, &mut ov, &mut written, 0) != 0 {
                    err = 0;
                } else {
                    err = GetLastError();
                }
            } else {
                CloseHandle(event);
                return Err("Timed out writing the 64-byte HID output report.".into());
            }
        }
        CloseHandle(event);
        if err != 0 {
            return Err(format!("WriteFile failed (error {err})."));
        }
        Ok(())
    }
}

/// One open Kraken V4 vendor-collection handle. The wired 0x056B headset drops host lighting
/// control when its HID handle closes, so the app keeps one handle open for the whole session
/// instead of opening and closing a handle for each report.
pub struct KrakenSession {
    handle: windows_sys::Win32::Foundation::HANDLE,
    device_path: String,
}

// The session is owned by the single UI thread; the handle is only used through `&self` or
// `&mut self` on that thread.
impl KrakenSession {
    pub fn device_path(&self) -> &str {
        &self.device_path
    }

    /// Write one 64-byte report-0x02 frame without waiting for a reply.
    pub fn send(&self, frame: &[u8; 64]) -> Result<(), String> {
        overlapped_write_64(self.handle, frame)
    }

    /// Read and drop input reports already queued on the handle (for example replies to
    /// streamed direct LED frames). Does not block: each read waits at most 1 ms and is
    /// cancelled on timeout. Returns the number of reports drained.
    pub fn drain_input(&self) -> usize {
        let mut drained = 0usize;
        unsafe {
            for _ in 0..32 {
                let event = CreateEventW(null(), 0, 0, null());
                if event.is_null() {
                    break;
                }
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let mut buf = [0u8; 64];
                let mut got = 0u32;
                let ok = ReadFile(self.handle, buf.as_mut_ptr(), 64, &mut got, &mut ov);
                let err = if ok == 0 { GetLastError() } else { 0 };
                let mut complete = ok != 0;
                if ok == 0 && err == ERROR_IO_PENDING {
                    let wait = WaitForSingleObject(event, 1);
                    if wait == WAIT_OBJECT_0 {
                        if GetOverlappedResult(self.handle, &mut ov, &mut got, 0) != 0 {
                            complete = true;
                        }
                    } else {
                        windows_sys::Win32::System::IO::CancelIoEx(self.handle, &ov);
                        let _ = WaitForSingleObject(event, 50);
                        CloseHandle(event);
                        break;
                    }
                }
                CloseHandle(event);
                if !complete || got != 64 {
                    break;
                }
                drained += 1;
            }
        }
        drained
    }

    /// Send one 64-byte report-0x02 frame and wait for the matching reply. A reply matches on
    /// report id, sequence, wireless flag, command echo, response id and checksum; the status
    /// byte is returned to the caller so a rejected command is named by its status.
    pub fn exchange(&self, frame: &[u8; 64], seq: u8, flag: u8, command: u8) -> Result<[u8; 64], String> {
        self.send(frame)?;
        std::thread::sleep(Duration::from_millis(4));
        unsafe {
            for _ in 0..6 {
                let event = CreateEventW(null(), 0, 0, null());
                if event.is_null() {
                    return Err("Could not create HID wait event.".into());
                }
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = event;
                let mut buf = [0u8; 64];
                let mut got = 0u32;
                let ok = ReadFile(self.handle, buf.as_mut_ptr(), 64, &mut got, &mut ov);
                if ok == 0 {
                    let err = GetLastError();
                    if err != ERROR_IO_PENDING {
                        CloseHandle(event);
                        return Err(format!("ReadFile failed (error {err})."));
                    }
                    let wait = WaitForSingleObject(event, 180);
                    if wait != WAIT_OBJECT_0 {
                        CloseHandle(event);
                        return Err("No reply from the headset. Check that it is powered on and linked.".into());
                    }
                    if GetOverlappedResult(self.handle, &mut ov, &mut got, 0) == 0 {
                        let err = GetLastError();
                        CloseHandle(event);
                        return Err(format!("GetOverlappedResult failed (error {err})."));
                    }
                }
                CloseHandle(event);
                if got == 64 && crate::driver::protocol::k64_reply_is_for(&buf, seq, flag, command) {
                    return Ok(buf);
                }
            }
            Err("No matching reply from the headset.".into())
        }
    }
}

impl Drop for KrakenSession {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

/// Open the vendor collection and keep the handle open for a lighting session.
pub fn kraken_v4_session_open(device_path: &str) -> Result<KrakenSession, String> {
    let handle = open_razer_rw_overlapped(device_path)?;
    Ok(KrakenSession { handle, device_path: device_path.to_string() })
}

/// Send one 64-byte report-0x02 frame without waiting for a reply, on a temporary handle.
pub fn kraken_v4_send(device_path: &str, frame: &[u8; 64]) -> Result<(), String> {
    let session = kraken_v4_session_open(device_path)?;
    session.send(frame)
}

/// Send one 64-byte report-0x02 frame and wait for the reply that matches the
/// sequence, wireless flag and command byte, on a temporary handle.
pub fn kraken_v4_exchange(device_path: &str, frame: &[u8; 64], seq: u8, flag: u8, command: u8) -> Result<[u8; 64], String> {
    let session = kraken_v4_session_open(device_path)?;
    session.exchange(frame, seq, flag, command)
}

/// Snapshot of running process names. Read-only.
pub fn list_processes() -> Vec<ProcessInfo> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = wide_to_string(entry.szExeFile.as_ptr(), 260);
                out.push(ProcessInfo { name, pid: entry.th32ProcessID });
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

/// Return the process name of the foreground window when it covers its monitor like a
/// fullscreen app. Read-only window queries: no hooks, no process access, no input injected.
/// Shell and Synapsis windows are filtered by the caller.
pub fn foreground_fullscreen_process(procs: &[ProcessInfo]) -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let m = info.rcMonitor;
        let tol = 2;
        let covers = rect.left <= m.left + tol
            && rect.top <= m.top + tol
            && rect.right >= m.right - tol
            && rect.bottom >= m.bottom - tol;
        if !covers {
            return None;
        }
        procs.iter().find(|p| p.pid == pid).map(|p| p.name.clone())
    }
}

/// Open a Razer HID interface, send one 90-byte feature report and read the
/// 90-byte feature response. Only called from the armed live engine.
///
/// Windows HID feature reports put the report ID in byte 0, so the 90-byte Razer report sits
/// at bytes 1..91 of a 91-byte buffer. Razer Synapse 4's filter driver keeps the vendor
/// collection busy: a read/write open can fail with access denied, so the open retries with
/// zero access, which still accepts HidD_SetFeature and HidD_GetFeature. Live test on a real
/// Ornata V3 (firmware 2.2): the 91-byte buffer was required (the collection reports feature
/// 91 B) and lighting writes sent with the Razer Synapse services running were applied and
/// read back from the keyboard.
pub fn hid_exchange(device_path: &str, report: &[u8; 90]) -> Result<[u8; 90], String> {
    let wide: Vec<u16> = device_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut handle = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            let rw_err = GetLastError();
            handle = CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                return Err(format!(
                    "Could not open HID interface (error {}; zero-access open error {}).",
                    rw_err,
                    GetLastError()
                ));
            }
        }
        let mut attrs = HIDD_ATTRIBUTES {
            Size: size_of::<HIDD_ATTRIBUTES>() as u32,
            VendorID: 0,
            ProductID: 0,
            VersionNumber: 0,
        };
        if HidD_GetAttributes(handle, &mut attrs) == 0 {
            CloseHandle(handle);
            return Err("HidD_GetAttributes failed.".into());
        }
        // Razer vendor IDs used by USB (0x1532) and older BLE parts (0x068E).
        if attrs.VendorID != RAZER_VENDOR_ID && attrs.VendorID != 0x068E {
            CloseHandle(handle);
            return Err(format!(
                "Refusing to write to non-Razer HID device (VID 0x{:04X}).",
                attrs.VendorID
            ));
        }
        let mut preparsed: PHIDP_PREPARSED_DATA = 0;
        let mut feature_len = 91u16;
        if HidD_GetPreparsedData(handle, &mut preparsed) != 0 {
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            if HidP_GetCaps(preparsed, &mut caps) == HIDP_STATUS_SUCCESS {
                feature_len = caps.FeatureReportByteLength;
            }
            HidD_FreePreparsedData(preparsed);
        }
        if feature_len == 0 {
            CloseHandle(handle);
            return Err("This HID collection has no feature report channel. Select another interface.".into());
        }
        if feature_len < 91 {
            CloseHandle(handle);
            return Err(format!(
                "This HID collection has {feature_len}-byte feature reports; a 90-byte Razer report with its report ID needs 91 bytes. Select the vendor collection."
            ));
        }
        let mut tx = vec![0u8; feature_len as usize];
        tx[1..91].copy_from_slice(report);
        let set_ok = HidD_SetFeature(handle, tx.as_ptr() as *const c_void, feature_len as u32);
        if set_ok == 0 {
            let err = GetLastError();
            CloseHandle(handle);
            return Err(format!("HidD_SetFeature failed (error {err})."));
        }
        let mut rx = vec![0u8; feature_len as usize];
        let get_ok = HidD_GetFeature(handle, rx.as_mut_ptr() as *mut c_void, feature_len as u32);
        let get_err = if get_ok == 0 { GetLastError() } else { 0 };
        CloseHandle(handle);
        if get_ok == 0 {
            return Err(format!("HidD_GetFeature failed (error {get_err})."));
        }
        let mut response = [0u8; 90];
        response.copy_from_slice(&rx[1..91]);
        Ok(response)
    }
}

// ---------------------------------------------------------------------------
// SendInput helpers for armed macro playback
// ---------------------------------------------------------------------------

fn key_input(vk: u16, up: bool) -> INPUT {
    unsafe {
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            dwExtraInfo: 0,
        };
        input
    }
}

fn unicode_input(unit: u16, up: bool) -> INPUT {
    unsafe {
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous.ki = KEYBDINPUT {
            wVk: 0,
            wScan: unit,
            dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            dwExtraInfo: 0,
        };
        input
    }
}

fn mouse_input(flags: u32, dx: i32, dy: i32, data: u32) -> INPUT {
    unsafe {
        let mut input: INPUT = std::mem::zeroed();
        input.r#type = INPUT_MOUSE;
        input.Anonymous.mi = MOUSEINPUT {
            dx,
            dy,
            mouseData: data,
            dwFlags: flags,
            time: 0,
            dwExtraInfo: 0,
        };
        input
    }
}

fn dispatch(inputs: &[INPUT]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(format!("SendInput injected {sent} of {} events.", inputs.len()));
    }
    Ok(())
}

fn vk_for_name(name: &str) -> Option<u16> {
    let upper = name.trim().to_ascii_uppercase();
    let vk = match upper.as_str() {
        "CTRL" | "CONTROL" | "LCTRL" | "LEFT CTRL" | "LEFTCTRL" => 0x11,
        "SHIFT" | "LSHIFT" | "LEFT SHIFT" | "LEFTSHIFT" => 0x10,
        "ALT" | "LALT" | "LEFT ALT" | "LEFTALT" => 0x12,
        "WIN" | "META" | "LWIN" | "LEFT META" | "LEFT WIN" | "LEFTMETA" => 0x5B,
        "RIGHTSHIFT" | "RIGHT SHIFT" | "RSHIFT" => 0xA1,
        "RIGHTCTRL" | "RIGHT CTRL" | "RCTRL" => 0xA3,
        "RIGHTALT" | "RIGHT ALT" | "RALT" | "ALTGR" => 0xA5,
        "RIGHTMETA" | "RIGHT META" | "RIGHT WIN" | "RWIN" => 0x5C,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "SPACE" | "SPACEBAR" => 0x20,
        "TAB" => 0x09,
        "BACKSPACE" | "BACK" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PAGE UP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PAGE DOWN" | "PGDN" => 0x22,
        "UP" | "ARROW UP" | "ARROWUP" => 0x26,
        "DOWN" | "ARROW DOWN" | "ARROWDOWN" => 0x28,
        "LEFT" | "ARROW LEFT" | "ARROWLEFT" => 0x25,
        "RIGHT" | "ARROW RIGHT" | "ARROWRIGHT" => 0x27,
        "CAPSLOCK" | "CAPS LOCK" => 0x14,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "NUMLOCK" => 0x90,
        "SCROLLLOCK" => 0x91,
        "PAUSE" => 0x13,
        "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73, "F5" => 0x74, "F6" => 0x75,
        "F7" => 0x76, "F8" => 0x77, "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
        _ => {
            let mut chars = name.trim().chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            let scan = unsafe { VkKeyScanW(ch as u16) };
            if scan == -1 {
                return None;
            }
            (scan & 0xFF) as u16
        }
    };
    Some(vk)
}

fn is_modifier(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_uppercase().as_str(),
        "CTRL" | "CONTROL" | "LCTRL" | "LEFT CTRL" | "LEFTCTRL" | "SHIFT" | "LSHIFT" | "LEFT SHIFT" | "LEFTSHIFT"
            | "ALT" | "LALT" | "LEFT ALT" | "LEFTALT" | "WIN" | "META" | "LWIN" | "LEFT META" | "LEFT WIN" | "LEFTMETA"
    )
}

/// Tap a key or chord such as "C" or "Ctrl+Shift+C".
pub fn send_key_chord(chord: &str) -> Result<(), String> {
    let parts: Vec<&str> = chord.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let key_name = parts.last().copied().ok_or_else(|| "Empty key chord.".to_string())?;
    let key_vk = vk_for_name(key_name).ok_or_else(|| format!("Unknown key '{key_name}'."))?;
    let mut mods = Vec::new();
    for part in &parts[..parts.len() - 1] {
        if !is_modifier(part) {
            return Err(format!("'{part}' is not a modifier key."));
        }
        mods.push(vk_for_name(part).ok_or_else(|| format!("Unknown modifier '{part}'."))?);
    }
    let mut inputs = Vec::new();
    for m in &mods {
        inputs.push(key_input(*m, false));
    }
    inputs.push(key_input(key_vk, false));
    inputs.push(key_input(key_vk, true));
    for m in mods.iter().rev() {
        inputs.push(key_input(*m, true));
    }
    dispatch(&inputs)
}

/// Hold or release one key (no chord modifiers). Used by KeyDown/KeyUp macro events.
pub fn send_key_state(name: &str, up: bool) -> Result<(), String> {
    if name.contains('+') {
        return send_key_chord(name);
    }
    let vk = vk_for_name(name).ok_or_else(|| format!("Unknown key '{name}'."))?;
    dispatch(&[key_input(vk, up)])
}

/// Type literal text with unicode keyboard events.
pub fn send_text_unicode(text: &str) -> Result<(), String> {
    for unit in text.encode_utf16() {
        dispatch(&[unicode_input(unit, false), unicode_input(unit, true)])?;
    }
    Ok(())
}

fn mouse_button_parts(button: &str) -> Option<(u32, u32, u32)> {
    let lower = button.to_ascii_lowercase();
    if lower.contains("left") {
        Some((MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0))
    } else if lower.contains("right") {
        Some((MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0))
    } else if lower.contains("middle") {
        Some((MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0))
    } else if lower.contains("back") || lower.contains("m4") {
        Some((MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1))
    } else if lower.contains("forward") || lower.contains("m5") {
        Some((MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2))
    } else {
        None
    }
}

pub fn send_mouse_button(button: &str, down: bool) -> Result<(), String> {
    let (down_flag, up_flag, data) =
        mouse_button_parts(button).ok_or_else(|| format!("Unknown mouse button '{button}'."))?;
    dispatch(&[mouse_input(if down { down_flag } else { up_flag }, 0, 0, data)])
}

pub fn send_mouse_move(dx: i32, dy: i32) -> Result<(), String> {
    dispatch(&[mouse_input(MOUSEEVENTF_MOVE, dx, dy, 0)])
}

pub fn send_scroll(notches: i32) -> Result<(), String> {
    dispatch(&[mouse_input(MOUSEEVENTF_WHEEL, 0, 0, (notches * 120) as u32)])
}

pub fn live_transport_supported() -> bool {
    LIVE_TRANSPORT_SUPPORTED
}

/// Windows HID handles never need a udev permission note.
pub fn hid_access_note() -> Option<String> {
    None
}

// ---------------------------------------------------------------------------
// HID device-change watch (live hotplug)
// ---------------------------------------------------------------------------

const WATCH_CLASS: &str = "SynapsisHidWatch";
const WATCH_TITLE: &str = "Synapsis HID device watch";

/// Which synthetic device-interface event a check hook sends to the watch window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceEvent {
    Arrival,
    Removal,
}

/// Watches Windows device-interface notifications for the HID class on a background
/// thread with a message-only window. `WM_DEVICECHANGE` arrival, removal and node-change
/// events set a flag that the UI picks up on its next frame; the UI then re-enumerates
/// HID interfaces read-only and rebuilds the device list. No device handle is opened.
pub struct DeviceWatcher {
    changed: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    hwnd: Arc<AtomicIsize>,
    stop: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

/// egui context woken on a device-change event, so hotplug is handled without a polling timer.
static WATCH_WAKE: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);
/// Set when Windows broadcasts a setting change (for example a Windows app theme change).
static THEME_CHANGED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn watch_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DEVICECHANGE => {
            let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AtomicBool;
            if !ctx.is_null() {
                match wparam as u32 {
                    DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE | DBT_DEVNODES_CHANGED => {
                        (*ctx).store(true, Ordering::Release);
                        let wake = WATCH_WAKE.lock().ok().and_then(|g| g.clone());
                        if let Some(ui) = wake {
                            ui.request_repaint();
                        }
                    }
                    _ => {}
                }
            }
            1
        }
        // Windows sends WM_SETTINGCHANGE to top-level windows when the app theme changes.
        // The UI checks the real System value on its next frame; no polling timer is needed.
        WM_SETTINGCHANGE => {
            THEME_CHANGED.store(true, Ordering::Release);
            let wake = WATCH_WAKE.lock().ok().and_then(|g| g.clone());
            if let Some(ui) = wake {
                ui.request_repaint();
            }
            0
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

fn run_device_watch(
    changed: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    hwnd_slot: Arc<AtomicIsize>,
    stop: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
) {
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let class_name: Vec<u16> = WATCH_CLASS.encode_utf16().chain(std::iter::once(0)).collect();
        let title: Vec<u16> = WATCH_TITLE.encode_utf16().chain(std::iter::once(0)).collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(watch_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        // Hidden top-level window (not shown, no taskbar button): Windows delivers real HID
        // device-interface notifications and broadcast WM_DEVICECHANGE here. A message-only
        // window is not a top-level window, so device broadcasts are not guaranteed there.
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            if let Ok(mut e) = error.lock() {
                *e = Some(format!("CreateWindowExW failed (error {}).", GetLastError()));
            }
            return;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::as_ptr(&changed) as isize);
        let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = std::mem::zeroed();
        filter.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        filter.dbcc_reserved = 0;
        filter.dbcc_classguid = GUID_DEVINTERFACE_HID;
        let notify = RegisterDeviceNotificationW(
            hwnd as HANDLE,
            &filter as *const DEV_BROADCAST_DEVICEINTERFACE_W as *const c_void,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        if notify.is_null() {
            if let Ok(mut e) = error.lock() {
                *e = Some(format!("RegisterDeviceNotificationW failed (error {}).", GetLastError()));
            }
            DestroyWindow(hwnd);
            return;
        }
        hwnd_slot.store(hwnd as isize, Ordering::SeqCst);
        ready.store(true, Ordering::Release);
        // Handshake with Drop: either Drop sees the window handle and posts WM_CLOSE, or this
        // thread sees the stop flag after storing the handle and closes the window itself.
        if stop.load(Ordering::SeqCst) {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterDeviceNotification(notify);
    }
}

impl DeviceWatcher {
    /// Start the watch window and wake `ctx` on device-change events.
    pub fn start_watching(ctx: eframe::egui::Context) -> Self {
        if let Ok(mut guard) = WATCH_WAKE.lock() {
            *guard = Some(ctx);
        }
        Self::start()
    }

    pub fn start() -> Self {
        let changed = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));
        let hwnd = Arc::new(AtomicIsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let error = Arc::new(Mutex::new(None));
        let (c, r, h, s, e) = (changed.clone(), ready.clone(), hwnd.clone(), stop.clone(), error.clone());
        let thread = std::thread::Builder::new()
            .name("synapsis-hid-watch".into())
            .spawn(move || {
                // Round 21: a panic in the hid watch thread must not end the app; the watcher
                // reports the error and the UI falls back to the 5 s read-only re-scan.
                let _ = crate::crash::guard_background("HID watch thread", (), move || run_device_watch(c, r, h, s, e));
            })
            .ok();
        let start = StdInstant::now();
        while !ready.load(Ordering::Acquire) && start.elapsed() < Duration::from_millis(1500) {
            if error.lock().map(|g| g.is_some()).unwrap_or(false) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Self { changed, ready, hwnd, stop, error, thread }
    }

    /// True when the watch window exists and device notifications are registered.
    pub fn is_armed(&self) -> bool {
        self.ready.load(Ordering::Acquire) && self.error.lock().map(|e| e.is_none()).unwrap_or(false)
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|e| e.clone())
    }

    /// True once after at least one device-change event arrived since the last call.
    pub fn take_change(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }

    /// True once after a Windows setting-change broadcast arrived since the last call.
    pub fn take_theme_change(&self) -> bool {
        THEME_CHANGED.swap(false, Ordering::AcqRel)
    }
}

impl Drop for DeviceWatcher {
    fn drop(&mut self) {
        if let Ok(mut guard) = WATCH_WAKE.lock() {
            *guard = None;
        }
        // SeqCst pairs with the store/load handshake in run_device_watch, so shutdown cannot
        // deadlock even when the watch thread was still starting up.
        self.stop.store(true, Ordering::SeqCst);
        let hwnd = self.hwnd.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Check hook, not a feature: send a synthetic `WM_DEVICECHANGE` event to the device-watch
/// window (the layer below the UI). Used by `--watch-check` and `--inject-device-event` to
/// exercise the hotplug path on a machine whose USB devices cannot be unplugged. The event
/// carries no device path; the watcher reacts by asking the UI to re-scan HID interfaces.
pub fn inject_device_event(event: DeviceEvent) -> Result<(), String> {
    unsafe {
        let class_name: Vec<u16> = WATCH_CLASS.encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = FindWindowW(class_name.as_ptr(), null());
        if hwnd.is_null() {
            return Err(format!("No running Synapsis device-watch window ('{WATCH_CLASS}') was found."));
        }
        let wparam = match event {
            DeviceEvent::Arrival => DBT_DEVICEARRIVAL,
            DeviceEvent::Removal => DBT_DEVICEREMOVECOMPLETE,
        } as WPARAM;
        // SendMessageW delivers WM_DEVICECHANGE synchronously; the event carries a
        // DEV_BROADCAST_DEVICEINTERFACE header for the HID interface class. The watch window
        // only reads the arrival/removal code in wParam, so the payload address is not
        // dereferenced and the same call also works from the --inject-device-event helper.
        let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = std::mem::zeroed();
        filter.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        filter.dbcc_reserved = 0;
        filter.dbcc_classguid = GUID_DEVINTERFACE_HID;
        let ret = SendMessageW(
            hwnd,
            WM_DEVICECHANGE,
            wparam,
            &filter as *const DEV_BROADCAST_DEVICEINTERFACE_W as LPARAM,
        );
        if ret == 0 {
            return Err(format!(
                "The Synapsis device-watch window did not accept the WM_DEVICECHANGE event (error {}).",
                GetLastError()
            ));
        }
        Ok(())
    }
}
