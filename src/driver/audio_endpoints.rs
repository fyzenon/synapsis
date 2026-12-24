//! Windows audio-endpoint volume and mute control for Razer Kraken V4 base-model endpoints.
//!
//! The Kraken V4 HID protocol has no speaker-volume or mic-volume command (it does have the
//! headset mic mute 0x55/0xE9 and game/chat balance 0xE5/0xE4 on the vendor collection).
//! Windows exposes playback and capture volume/mute through USB Audio Class feature units, so
//! we use the Core Audio endpoint interfaces for the physical Kraken V4 playback/capture
//! endpoints only. Mapping is implemented only for the base wired model (0x056B) and wireless
//! dongle (0x056C). The Audio and Mic tabs check the game and Audio Guard gates before calling
//! these functions.

#[derive(Clone, Debug, Default)]
pub struct AudioEndpointInfo {
    pub render_found: bool,
    pub render_name: String,
    pub render_volume: u8,
    pub render_muted: bool,
    pub capture_found: bool,
    pub capture_name: String,
    pub capture_volume: u8,
    pub capture_muted: bool,
}

/// Windows audio endpoint and THX container identifiers for the Kraken V4.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThxEndpointIds {
    /// PKEY_Device_ContainerId formatted as `{GUID}` (THX `DeviceInitialize` key).
    pub container_id: String,
    pub render_id: String,
    pub capture_id: String,
    pub render_name: String,
    pub capture_name: String,
}

/// True when Windows endpoint volume/mute mapping exists for this PID.
pub fn endpoint_pid_supported(pid: u16) -> bool {
    matches!(pid, 0x056B | 0x056C)
}

const UNSUPPORTED_PID: &str = "Windows audio endpoint mapping is only implemented for Kraken V4 base models (0x056B wired, 0x056C dongle).";

#[cfg(windows)]
mod imp {
    use super::{endpoint_pid_supported, AudioEndpointInfo, UNSUPPORTED_PID};
    use windows::core::PROPVARIANT;
    use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_ContainerId, PKEY_Device_FriendlyName};
    use windows::Win32::Foundation::{BOOL, RPC_E_CHANGED_MODE};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eRender, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::{PropVariantToGUID, PropVariantToStringAlloc};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };

    struct ComGuard {
        uninit: bool,
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn com_init() -> Result<ComGuard, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(ComGuard { uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(ComGuard { uninit: false })
        } else {
            Err(format!("COM init failed: {hr:?}"))
        }
    }

    fn prop_string(prop: &PROPVARIANT) -> String {
        unsafe {
            match PropVariantToStringAlloc(prop) {
                Ok(pw) if !pw.is_null() => {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                    s
                }
                _ => String::new(),
            }
        }
    }

    fn find_endpoint(
        enumerator: &IMMDeviceEnumerator,
        flow: EDataFlow,
        capture: bool,
        pid: u16,
    ) -> Result<Option<(IMMDevice, String)>, String> {
        let coll = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }.map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
        let count = unsafe { coll.GetCount() }.map_err(|e| format!("GetCount failed: {e}"))?;
        let mut best: Option<(i32, IMMDevice, String)> = None;
        for i in 0..count {
            let Ok(dev) = (unsafe { coll.Item(i) }) else { continue };
            let Ok(store) = (unsafe { dev.OpenPropertyStore(STGM_READ) }) else { continue };
            let Ok(prop) = (unsafe { store.GetValue(&PKEY_Device_FriendlyName) }) else { continue };
            let name = prop_string(&prop);
            let lower = name.to_lowercase();
            if !lower.contains("kraken v4") {
                continue;
            }
            // The wired cable (0x056B) shows "Kraken V4 USB"; the dongle (0x056C) shows "Kraken V4".
            let usb_named = lower.contains("kraken v4 usb");
            if (pid == 0x056B) != usb_named {
                continue;
            }
            let mut score = 0i32;
            if lower.contains("thx") || lower.contains("spatial") {
                score -= 5;
            }
            if capture {
                if lower.contains("chat") || lower.contains("mic") {
                    score += 2;
                }
            } else if lower.contains("game") {
                score += 2;
            } else if lower.contains("chat") {
                score -= 2;
            }
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, dev, name));
            }
        }
        Ok(best.map(|(_, d, n)| (d, n)))
    }

    fn endpoint_thx_ids(dev: &IMMDevice) -> Result<(String, String), String> {
        let id_ptr = unsafe { dev.GetId() }.map_err(|e| format!("GetId failed: {e}"))?;
        let id = unsafe { id_ptr.to_string() }.unwrap_or_default();
        unsafe { CoTaskMemFree(Some(id_ptr.0 as *const core::ffi::c_void)) };
        let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.map_err(|e| format!("OpenPropertyStore failed: {e}"))?;
        let prop = unsafe { store.GetValue(&PKEY_Device_ContainerId) }.map_err(|e| format!("GetValue(ContainerId) failed: {e}"))?;
        let guid = unsafe { PropVariantToGUID(&prop) }.map_err(|e| format!("PropVariantToGUID failed: {e}"))?;
        let d = guid.data4;
        let container = format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            guid.data1, guid.data2, guid.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
        );
        Ok((id, container))
    }

    fn endpoint_volume(dev: &IMMDevice) -> Result<IAudioEndpointVolume, String> {
        unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.map_err(|e| format!("Activate endpoint volume failed: {e}"))
    }

    fn read_volume(dev: &IMMDevice) -> Result<(u8, bool), String> {
        let vol = endpoint_volume(dev)?;
        let scalar = unsafe { vol.GetMasterVolumeLevelScalar() }.map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
        let muted = unsafe { vol.GetMute() }.map_err(|e| format!("GetMute failed: {e}"))?.as_bool();
        Ok((scalar.clamp(0.0, 1.0).mul_add(100.0, 0.5).floor() as u8, muted))
    }

    fn write_volume(dev: &IMMDevice, percent: u8, mute: bool) -> Result<(u8, bool), String> {
        let vol = endpoint_volume(dev)?;
        let percent = percent.min(100);
        unsafe { vol.SetMasterVolumeLevelScalar(f32::from(percent) / 100.0, std::ptr::null()) }.map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
        unsafe { vol.SetMute(BOOL::from(mute), std::ptr::null()) }.map_err(|e| format!("SetMute failed: {e}"))?;
        // Read the endpoint back after the write so every Windows volume/mute change is
        // verified from the device endpoint instead of only trusting the setter call.
        let (read_percent, read_mute) = read_volume(dev)?;
        if read_percent != percent || read_mute != mute {
            return Err(format!(
                "Windows endpoint read-back mismatch: read {read_percent}%{} but wrote {percent}%{}.",
                if read_mute { ", muted" } else { "" },
                if mute { ", muted" } else { "" }
            ));
        }
        Ok((read_percent, read_mute))
    }

    /// Write only the volume scalar and read back only the volume scalar. Mute is not touched;
    /// no default device is changed and no other endpoint is opened.
    fn write_volume_only(dev: &IMMDevice, percent: u8) -> Result<u8, String> {
        let vol = endpoint_volume(dev)?;
        let percent = percent.min(100);
        unsafe { vol.SetMasterVolumeLevelScalar(f32::from(percent) / 100.0, std::ptr::null()) }.map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
        let scalar = unsafe { vol.GetMasterVolumeLevelScalar() }.map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
        let read = scalar.clamp(0.0, 1.0).mul_add(100.0, 0.5).floor() as u8;
        if read != percent {
            return Err(format!("Windows endpoint read-back mismatch: read {read}% but wrote {percent}%."));
        }
        Ok(read)
    }

    /// Write only the mute flag and read back only the mute flag. Volume is not touched.
    fn write_mute_only(dev: &IMMDevice, mute: bool) -> Result<bool, String> {
        let vol = endpoint_volume(dev)?;
        unsafe { vol.SetMute(BOOL::from(mute), std::ptr::null()) }.map_err(|e| format!("SetMute failed: {e}"))?;
        let read = unsafe { vol.GetMute() }.map_err(|e| format!("GetMute failed: {e}"))?.as_bool();
        if read != mute {
            return Err(format!("Windows endpoint read-back mismatch: read mute {} but wrote {}.", read, mute));
        }
        Ok(read)
    }

    fn endpoint_single(pid: u16, capture: bool, volume: Option<u8>, mute: Option<bool>) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let (dev, name) = if capture {
                find_endpoint(en, eCapture, true, pid)?.ok_or_else(|| "No active Razer Kraken V4 capture endpoint was found.".to_string())?
            } else {
                find_endpoint(en, eRender, false, pid)?.ok_or_else(|| "No active Razer Kraken V4 playback endpoint was found.".to_string())?
            };
            let side = if capture { "microphone" } else { "playback" };
            match (volume, mute) {
                (Some(percent), None) => {
                    let v = write_volume_only(&dev, percent)?;
                    Ok(format!("Windows {side} volume set to {v}% and read back on '{name}'. Only the volume was written."))
                }
                (None, Some(m)) => {
                    let m = write_mute_only(&dev, m)?;
                    Ok(format!("Windows {side} mute set to {m} and read back on '{name}'. Only mute was written."))
                }
                _ => Err("Single-setting write needs exactly one of volume or mute.".into()),
            }
        })
    }

    pub fn apply_single_volume(pid: u16, capture: bool, percent: u8) -> Result<String, String> {
        endpoint_single(pid, capture, Some(percent), None)
    }

    pub fn apply_single_mute(pid: u16, capture: bool, mute: bool) -> Result<String, String> {
        endpoint_single(pid, capture, None, Some(mute))
    }

    fn with_enumerator<T>(f: impl FnOnce(&IMMDeviceEnumerator) -> Result<T, String>) -> Result<T, String> {
        let _com = com_init()?;
        let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        f(&enumerator)
    }

    pub fn read(pid: u16) -> Result<AudioEndpointInfo, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let mut out = AudioEndpointInfo::default();
            let mut errors: Vec<String> = Vec::new();
            if let Some((dev, name)) = find_endpoint(en, eRender, false, pid)? {
                out.render_found = true;
                out.render_name = name.clone();
                match read_volume(&dev) {
                    Ok((v, m)) => {
                        out.render_volume = v;
                        out.render_muted = m;
                    }
                    Err(e) => errors.push(format!("playback '{name}': {e}")),
                }
            }
            if let Some((dev, name)) = find_endpoint(en, eCapture, true, pid)? {
                out.capture_found = true;
                out.capture_name = name.clone();
                match read_volume(&dev) {
                    Ok((v, m)) => {
                        out.capture_volume = v;
                        out.capture_muted = m;
                    }
                    Err(e) => errors.push(format!("microphone '{name}': {e}")),
                }
            }
            if !errors.is_empty() {
                return Err(format!("Windows audio read failed ({}).", errors.join("; ")));
            }
            if !out.render_found && !out.capture_found {
                return Err("No active Razer Kraken V4 Windows audio endpoint was found.".into());
            }
            Ok(out)
        })
    }

    pub fn thx_endpoints(pid: u16) -> Result<super::ThxEndpointIds, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let (render, render_name) = find_endpoint(en, eRender, false, pid)?
                .ok_or_else(|| "No active Razer Kraken V4 playback endpoint was found for THX.".to_string())?;
            let (capture, capture_name) = find_endpoint(en, eCapture, true, pid)?
                .ok_or_else(|| "No active Razer Kraken V4 capture endpoint was found for THX.".to_string())?;
            let (render_id, render_container) = endpoint_thx_ids(&render)?;
            let (capture_id, capture_container) = endpoint_thx_ids(&capture)?;
            if render_container != capture_container {
                return Err(format!(
                    "Kraken V4 playback and microphone endpoints report different containers ({render_container} and {capture_container})."
                ));
            }
            Ok(super::ThxEndpointIds {
                container_id: render_container,
                render_id,
                capture_id,
                render_name,
                capture_name,
            })
        })
    }

    /// Playback endpoint only. The capture endpoint is never opened, activated or written here,
    /// so a playback change cannot touch the microphone or trigger a headset/Windows mic chime.
    pub fn apply_render(pid: u16, render_volume: u8, render_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let Some((dev, name)) = find_endpoint(en, eRender, false, pid)? else {
                return Err("No active Razer Kraken V4 playback endpoint was found.".into());
            };
            let (v, m) = write_volume(&dev, render_volume, render_mute)?;
            Ok(format!(
                "Windows playback updated and read back (playback '{name}' read back {v}%{}). The capture endpoint was not touched.",
                if m { ", muted" } else { "" }
            ))
        })
    }

    /// Capture endpoint only. Used by the Mic tab Apply to headset.
    pub fn apply_capture(pid: u16, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let Some((dev, name)) = find_endpoint(en, eCapture, true, pid)? else {
                return Err("No active Razer Kraken V4 capture endpoint was found.".into());
            };
            let (v, m) = write_volume(&dev, capture_volume, capture_mute)?;
            Ok(format!(
                "Windows microphone updated and read back (microphone '{name}' read back {v}%{}).",
                if m { ", muted" } else { "" }
            ))
        })
    }

    #[allow(dead_code)]
    pub fn apply(pid: u16, render_volume: u8, render_mute: bool, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        with_enumerator(|en| {
            let mut done = Vec::new();
            if let Some((dev, name)) = find_endpoint(en, eRender, false, pid)? {
                let (v, m) = write_volume(&dev, render_volume, render_mute)?;
                done.push(format!("playback '{name}' read back {v}%{}", if m { ", muted" } else { "" }));
            }
            if let Some((dev, name)) = find_endpoint(en, eCapture, true, pid)? {
                let (v, m) = write_volume(&dev, capture_volume, capture_mute)?;
                done.push(format!("microphone '{name}' read back {v}%{}", if m { ", muted" } else { "" }));
            }
            if done.is_empty() {
                return Err("No active Razer Kraken V4 Windows audio endpoint was found.".into());
            }
            Ok(format!("Windows audio updated and read back ({}).", done.join(", ")))
        })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    //! Linux audio endpoints through `pactl` (PulseAudio, and PipeWire's pulse server).
    //! Only the named Kraken V4 sink/source is read or written: the default device is never
    //! changed, the endpoint is never re-initialised and no chime is played. Changing the
    //! microphone volume writes only the source volume and reads only the source volume back.
    use super::{endpoint_pid_supported, AudioEndpointInfo, ThxEndpointIds, UNSUPPORTED_PID};
    use std::process::{Command, Stdio};

    fn pactl(args: &[&str]) -> Result<String, String> {
        let out = Command::new("pactl")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    "pactl was not found on PATH. Install pulseaudio-utils (PulseAudio) or pipewire-pulse tools to control the headset audio.".to_string()
                } else {
                    format!("pactl did not start: {e}")
                }
            })?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let lower = format!("{err} {stdout}").to_ascii_lowercase();
            if lower.contains("connection failure") || lower.contains("connection refused") || lower.contains("no such file") || lower.contains("failed to connect") || lower.contains("no valid server") {
                return Err(format!("PulseAudio/PipeWire is not reachable ({err})."));
            }
            let detail = if err.is_empty() { stdout.trim().to_string() } else { err };
            return Err(format!("pactl {} failed: {detail}", args.first().copied().unwrap_or("")));
        }
        Ok(stdout)
    }

    #[derive(Clone)]
    struct Endpoint {
        name: String,
        text: String,
    }

    fn list_endpoints(capture: bool) -> Result<Vec<Endpoint>, String> {
        let out = pactl(&["list", if capture { "sources" } else { "sinks" }])?;
        let mut eps = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        for line in out.lines().chain(std::iter::once("")) {
            if line.trim().is_empty() {
                if !cur.is_empty() {
                    let joined = cur.join("\n");
                    let low = joined.to_ascii_lowercase();
                    let name = cur
                        .iter()
                        .find_map(|l| l.trim().strip_prefix("Name:").map(|s| s.trim().to_string()))
                        .unwrap_or_default();
                    let desc = cur
                        .iter()
                        .find_map(|l| l.trim().strip_prefix("Description:").map(|s| s.trim().to_string()))
                        .or_else(|| {
                            cur.iter().find_map(|l| {
                                l.trim()
                                    .strip_prefix("device.description =")
                                    .map(|s| s.trim().trim_matches('"').to_string())
                            })
                        })
                        .unwrap_or_else(|| name.clone());
                    let mut text = low;
                    text.push('\n');
                    text.push_str(&desc.to_ascii_lowercase());
                    if !name.is_empty() {
                        eps.push(Endpoint { name, text });
                    }
                    cur.clear();
                }
                continue;
            }
            let t = line.trim();
            if t.starts_with("Sink #") || t.starts_with("Source #") {
                cur.clear();
            }
            cur.push(line.to_string());
        }
        Ok(eps)
    }

    /// Pick the Kraken V4 playback sink (capture = false) or microphone source (capture = true)
    /// for the wired (0x056B, "Kraken V4 USB") or dongle (0x056C, "Kraken V4") model.
    fn find_endpoint(capture: bool, pid: u16) -> Result<Option<Endpoint>, String> {
        let eps = list_endpoints(capture)?;
        let mut best: Option<(i32, Endpoint)> = None;
        for ep in eps {
            // Monitor sources are "Monitor of <sink>" and named <sink>.monitor. A normal
            // source also prints "Monitor of Sink: n/a", so only those two signs count.
            if capture && (ep.name.ends_with(".monitor") || ep.text.contains("description: monitor of")) {
                continue;
            }
            if !ep.text.contains("kraken v4") {
                continue;
            }
            let usb_named = ep.text.contains("kraken v4 usb");
            if (pid == 0x056B) != usb_named {
                continue;
            }
            let mut score = 0i32;
            if ep.text.contains("thx") || ep.text.contains("spatial") {
                score -= 5;
            }
            if capture {
                if ep.text.contains("chat") || ep.text.contains("mic") {
                    score += 2;
                }
            } else if ep.text.contains("game") {
                score += 2;
            } else if ep.text.contains("chat") {
                score -= 2;
            }
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, ep));
            }
        }
        Ok(best.map(|(_, e)| e))
    }

    fn parse_percent(text: &str) -> Option<u8> {
        for tok in text.split_whitespace() {
            if let Some(p) = tok.strip_suffix('%') {
                let digits: String = p.chars().filter(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() && digits.len() == p.chars().filter(|c| c.is_ascii_digit()).count() {
                    if let Ok(v) = digits.parse::<u32>() {
                        return Some(v.min(100) as u8);
                    }
                }
            }
        }
        None
    }

    fn get_volume(capture: bool, name: &str) -> Result<u8, String> {
        let out = pactl(&[if capture { "get-source-volume" } else { "get-sink-volume" }, name])?;
        parse_percent(&out).ok_or_else(|| format!("Could not read the volume of '{name}' from pactl output."))
    }

    fn get_mute(capture: bool, name: &str) -> Result<bool, String> {
        let out = pactl(&[if capture { "get-source-mute" } else { "get-sink-mute" }, name])?;
        let lower = out.to_ascii_lowercase();
        if lower.contains("yes") || lower.contains("muted: 1") || lower.trim().ends_with("1") {
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn set_volume(capture: bool, name: &str, percent: u8) -> Result<(), String> {
        let pct = format!("{}%", percent.min(100));
        pactl(&[if capture { "set-source-volume" } else { "set-sink-volume" }, name, &pct]).map(|_| ())
    }

    fn set_mute(capture: bool, name: &str, mute: bool) -> Result<(), String> {
        pactl(&[if capture { "set-source-mute" } else { "set-sink-mute" }, name, if mute { "1" } else { "0" }]).map(|_| ())
    }

    fn write_volume(capture: bool, ep: &Endpoint, percent: u8) -> Result<(u8, bool), String> {
        let percent = percent.min(100);
        set_volume(capture, &ep.name, percent)?;
        let read_v = get_volume(capture, &ep.name)?;
        if read_v != percent {
            return Err(format!("Linux endpoint read-back mismatch: read {read_v}% but wrote {percent}%."));
        }
        Ok((read_v, get_mute(capture, &ep.name)?))
    }

    fn write_volume_mute(capture: bool, ep: &Endpoint, percent: u8, mute: bool) -> Result<(u8, bool), String> {
        let percent = percent.min(100);
        set_volume(capture, &ep.name, percent)?;
        set_mute(capture, &ep.name, mute)?;
        let read_v = get_volume(capture, &ep.name)?;
        let read_m = get_mute(capture, &ep.name)?;
        if read_v != percent || read_m != mute {
            return Err(format!(
                "Linux endpoint read-back mismatch: read {read_v}%{} but wrote {percent}%{}.",
                if read_m { ", muted" } else { "" },
                if mute { ", muted" } else { "" }
            ));
        }
        Ok((read_v, read_m))
    }

    fn write_volume_only(capture: bool, ep: &Endpoint, percent: u8) -> Result<u8, String> {
        let percent = percent.min(100);
        set_volume(capture, &ep.name, percent)?;
        let read = get_volume(capture, &ep.name)?;
        if read != percent {
            return Err(format!("Linux endpoint read-back mismatch: read {read}% but wrote {percent}%."));
        }
        Ok(read)
    }

    fn write_mute_only(capture: bool, ep: &Endpoint, mute: bool) -> Result<bool, String> {
        set_mute(capture, &ep.name, mute)?;
        let read = get_mute(capture, &ep.name)?;
        if read != mute {
            return Err(format!("Linux endpoint read-back mismatch: read mute {read} but wrote {mute}."));
        }
        Ok(read)
    }

    fn endpoint_single(pid: u16, capture: bool, volume: Option<u8>, mute: Option<bool>) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        let ep = find_endpoint(capture, pid)?.ok_or_else(|| {
            if capture {
                "No Razer Kraken V4 microphone source was found in PulseAudio/PipeWire.".to_string()
            } else {
                "No Razer Kraken V4 playback sink was found in PulseAudio/PipeWire.".to_string()
            }
        })?;
        let side = if capture { "microphone" } else { "playback" };
        match (volume, mute) {
            (Some(percent), None) => {
                let v = write_volume_only(capture, &ep, percent)?;
                Ok(format!("Linux {side} volume set to {v}% and read back on '{}'. Only the volume was written.", ep.name))
            }
            (None, Some(m)) => {
                let m = write_mute_only(capture, &ep, m)?;
                Ok(format!("Linux {side} mute set to {m} and read back on '{}'. Only mute was written.", ep.name))
            }
            _ => Err("Single-setting write needs exactly one of volume or mute.".into()),
        }
    }

    pub fn apply_single_volume(pid: u16, capture: bool, percent: u8) -> Result<String, String> {
        endpoint_single(pid, capture, Some(percent), None)
    }

    pub fn apply_single_mute(pid: u16, capture: bool, mute: bool) -> Result<String, String> {
        endpoint_single(pid, capture, None, Some(mute))
    }

    pub fn read(pid: u16) -> Result<AudioEndpointInfo, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        let mut out = AudioEndpointInfo::default();
        let mut errors: Vec<String> = Vec::new();
        if let Some(ep) = find_endpoint(false, pid)? {
            out.render_found = true;
            out.render_name = ep.name.clone();
            match (get_volume(false, &ep.name), get_mute(false, &ep.name)) {
                (Ok(v), Ok(m)) => {
                    out.render_volume = v;
                    out.render_muted = m;
                }
                (v, m) => errors.push(format!("playback '{}': {}", ep.name, v.err().or(m.err()).unwrap_or_default())),
            }
        }
        if let Some(ep) = find_endpoint(true, pid)? {
            out.capture_found = true;
            out.capture_name = ep.name.clone();
            match (get_volume(true, &ep.name), get_mute(true, &ep.name)) {
                (Ok(v), Ok(m)) => {
                    out.capture_volume = v;
                    out.capture_muted = m;
                }
                (v, m) => errors.push(format!("microphone '{}': {}", ep.name, v.err().or(m.err()).unwrap_or_default())),
            }
        }
        if !errors.is_empty() {
            return Err(format!("Linux audio read failed ({}).", errors.join("; ")));
        }
        if !out.render_found && !out.capture_found {
            return Err("No Razer Kraken V4 PulseAudio/PipeWire audio endpoint was found. Check that the headset is connected and shown in your sound settings.".into());
        }
        Ok(out)
    }

    pub fn thx_endpoints(pid: u16) -> Result<ThxEndpointIds, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("THX V3 audio processing needs the Windows THX library and is not available on Linux.".into())
    }

    /// Playback sink only. The microphone source is never touched here.
    pub fn apply_render(pid: u16, render_volume: u8, render_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        let Some(ep) = find_endpoint(false, pid)? else {
            return Err("No Razer Kraken V4 playback sink was found in PulseAudio/PipeWire.".into());
        };
        let (v, m) = write_volume_mute(false, &ep, render_volume, render_mute)?;
        Ok(format!(
            "Linux playback updated and read back (playback '{}' read back {v}%{}). The microphone source was not touched.",
            ep.name,
            if m { ", muted" } else { "" }
        ))
    }

    /// Microphone source only (volume and mute in one go).
    pub fn apply_capture(pid: u16, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        let Some(ep) = find_endpoint(true, pid)? else {
            return Err("No Razer Kraken V4 microphone source was found in PulseAudio/PipeWire.".into());
        };
        let (v, m) = write_volume_mute(true, &ep, capture_volume, capture_mute)?;
        Ok(format!(
            "Linux microphone updated and read back (microphone '{}' read back {v}%{}).",
            ep.name,
            if m { ", muted" } else { "" }
        ))
    }

    pub fn apply(pid: u16, render_volume: u8, render_mute: bool, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        let mut done = Vec::new();
        if let Some(ep) = find_endpoint(false, pid)? {
            let (v, m) = write_volume_mute(false, &ep, render_volume, render_mute)?;
            done.push(format!("playback '{}' read back {v}%{}", ep.name, if m { ", muted" } else { "" }));
        }
        if let Some(ep) = find_endpoint(true, pid)? {
            let (v, m) = write_volume_mute(true, &ep, capture_volume, capture_mute)?;
            done.push(format!("microphone '{}' read back {v}%{}", ep.name, if m { ", muted" } else { "" }));
        }
        if done.is_empty() {
            return Err("No Razer Kraken V4 PulseAudio/PipeWire audio endpoint was found.".into());
        }
        Ok(format!("Linux audio updated and read back ({}).", done.join(", ")))
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
mod imp {
    use super::{endpoint_pid_supported, AudioEndpointInfo, UNSUPPORTED_PID};

    pub fn read(pid: u16) -> Result<AudioEndpointInfo, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn apply(pid: u16, _render_volume: u8, _render_mute: bool, _capture_volume: u8, _capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn apply_render(pid: u16, _render_volume: u8, _render_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn apply_capture(pid: u16, _capture_volume: u8, _capture_mute: bool) -> Result<String, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn apply_single_volume(_pid: u16, _capture: bool, _percent: u8) -> Result<String, String> {
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn apply_single_mute(_pid: u16, _capture: bool, _mute: bool) -> Result<String, String> {
        Err("Windows audio endpoints are not available on this platform.".into())
    }

    pub fn thx_endpoints(pid: u16) -> Result<super::ThxEndpointIds, String> {
        if !endpoint_pid_supported(pid) {
            return Err(UNSUPPORTED_PID.into());
        }
        Err("Windows audio endpoints are not available on this platform.".into())
    }
}

/// Read the current Kraken V4 playback and microphone endpoint volume/mute state.
/// `pid` selects the wired cable (`0x056B`) or the wireless dongle (`0x056C`).
pub fn read_kraken(pid: u16) -> Result<AudioEndpointInfo, String> {
    imp::read(pid)
}

/// Apply playback and microphone volume/mute settings in one COM session.
pub fn apply_kraken(pid: u16, render_volume: u8, render_mute: bool, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
    imp::apply(pid, render_volume, render_mute, capture_volume, capture_mute)
}

/// Write only the Windows playback endpoint (volume and mute). Never touches the capture endpoint.
pub fn apply_kraken_render(pid: u16, render_volume: u8, render_mute: bool) -> Result<String, String> {
    imp::apply_render(pid, render_volume, render_mute)
}

/// Write only the Windows capture endpoint (microphone volume and mute).
pub fn apply_kraken_capture(pid: u16, capture_volume: u8, capture_mute: bool) -> Result<String, String> {
    imp::apply_capture(pid, capture_volume, capture_mute)
}

/// Write one Windows endpoint value only: capture volume (`capture = true`) or playback volume.
/// A single SetMasterVolumeLevelScalar call plus volume read-back; mute is not touched, no
/// default device is changed and no other endpoint is opened.
pub fn apply_kraken_volume_only(pid: u16, capture: bool, percent: u8) -> Result<String, String> {
    imp::apply_single_volume(pid, capture, percent)
}

/// Write one Windows endpoint mute flag only with mute read-back. Volume is not touched.
pub fn apply_kraken_mute_only(pid: u16, capture: bool, mute: bool) -> Result<String, String> {
    imp::apply_single_mute(pid, capture, mute)
}

/// Resolve the Kraken V4 audio endpoint container id and render/capture endpoint ids for THX.
pub fn thx_endpoints(pid: u16) -> Result<ThxEndpointIds, String> {
    imp::thx_endpoints(pid)
}

#[cfg(test)]
mod tests {
    use super::endpoint_pid_supported;

    /// Real PulseAudio/PipeWire endpoints test. Needs a running server with a "Razer Kraken V4"
    /// sink and source (for example null sink/source modules with those descriptions). Run:
    /// `cargo test --lib pulse_endpoints -- --ignored --nocapture`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a running PulseAudio/PipeWire server with Kraken V4 named endpoints"]
    fn pulse_endpoints_write_and_read_back_without_touching_the_other_side() {
        let before = super::read_kraken(0x056C).expect("Kraken V4 sink/source must exist in PulseAudio/PipeWire");
        assert!(before.render_found && before.capture_found, "both sink and source expected: {before:?}");
        // Microphone volume only: capture volume changes and reads back; mute and playback stay.
        let msg = super::apply_kraken_volume_only(0x056C, true, 37).expect("set mic volume");
        assert!(msg.contains("37%"), "{msg}");
        let a = super::read_kraken(0x056C).expect("read back");
        assert_eq!(a.capture_volume, 37);
        assert_eq!(a.capture_muted, before.capture_muted);
        assert_eq!(a.render_volume, before.render_volume);
        assert_eq!(a.render_muted, before.render_muted);
        // Microphone mute only: volume stays 37, playback untouched.
        let m = !before.capture_muted;
        let msg = super::apply_kraken_mute_only(0x056C, true, m).expect("set mic mute");
        assert!(msg.contains("Only mute was written"), "{msg}");
        let b = super::read_kraken(0x056C).expect("read back");
        assert_eq!(b.capture_muted, m);
        assert_eq!(b.capture_volume, 37);
        // Playback only: sink volume/mute change, the microphone stays exactly as it was.
        let msg = super::apply_kraken_render(0x056C, 55, false).expect("set playback");
        assert!(msg.contains("55%") && msg.contains("microphone source was not touched"), "{msg}");
        let c = super::read_kraken(0x056C).expect("read back");
        assert_eq!(c.render_volume, 55);
        assert!(!c.render_muted);
        assert_eq!(c.capture_volume, 37);
        assert_eq!(c.capture_muted, m);
        // THX V3 is Windows-only: on Linux the call refuses plainly (controls are hidden).
        let thx = super::thx_endpoints(0x056C).unwrap_err();
        assert!(thx.contains("not available on Linux"), "{thx}");
    }

    #[test]
    fn endpoint_mapping_is_limited_to_kraken_v4_base_models() {
        assert!(endpoint_pid_supported(0x056B));
        assert!(endpoint_pid_supported(0x056C));
        assert!(!endpoint_pid_supported(0x0567));
        assert!(!endpoint_pid_supported(0x0568));
        assert!(!endpoint_pid_supported(0x0587));
        assert!(!endpoint_pid_supported(0x0588));
        assert!(!endpoint_pid_supported(0x0001));
    }
}
