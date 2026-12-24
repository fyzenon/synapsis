//! THX V3 native API bridge for Kraken V4 THX Spatial Audio and microphone enhancement.
//!
//! Razer Synapse controls the Kraken V4 THX effects through `ThxV3Native_v1.1.42.1.dll`
//! (RazerAppEngine `thxv3common`). The DLL is loaded at runtime, so Synapsis builds and runs
//! without Synapse installed. The THX device is identified by the Windows audio endpoint
//! container id and capture endpoint id; the DLL is initialized with `DeviceInitialize` and
//! `SetCaptureDevice` before any THX render or capture getter/setter is used.
//!
//! Verified live on 2026-12-19: every setter below returns true, and the matching getter
//! returns the written value (see `verification/round8-thx-write-readback.log`).

use crate::core::model::AudioSettings;

/// THX native bridge is mapped for the Kraken V4 base wired model (0x056B) and dongle (0x056C).
pub fn thx_supported_pid(pid: u16) -> bool {
    matches!(pid, 0x056B | 0x056C)
}

/// True when THX V3 processing can run on this OS. The THX V3 native library exists for
/// Windows only; on Linux the THX controls are hidden (the model facts above stay true).
pub fn thx_available() -> bool {
    cfg!(windows)
}

/// Synapse `useScaling_MicNoiseCancellation` default: UI 10..=100 <-> THX 10..=60.
pub fn noise_reduction_ui_to_thx(ui: u8) -> i32 {
    let ui = ui.clamp(10, 100) as f32;
    (((ui - 10.0) / 90.0) * 50.0 + 10.0).round() as i32
}

/// Inverse of `noise_reduction_ui_to_thx`, rounded to the Synapse UI scale.
pub fn noise_reduction_thx_to_ui(thx: i32) -> u8 {
    let thx = thx.clamp(10, 60) as f32;
    ((((thx - 10.0) / 50.0) * 90.0 + 10.0).round()).clamp(10.0, 100.0) as u8
}

/// Synapse mic sensitivity slider 1..=5 maps to THX voice gate dB: 10*n - 70 (-60..=-20 dB).
/// Live read-back: sensitivity 2 = -50.0 dB (profile default).
pub fn sensitivity_to_db(sensitivity: u8) -> f32 {
    10.0 * f32::from(sensitivity.clamp(1, 5)) - 70.0
}

/// Read a THX voice gate dB value back as the Synapse sensitivity step 1..=5.
pub fn db_to_sensitivity(db: f32) -> u8 {
    (((db + 70.0) / 10.0).round() as i32).clamp(1, 5) as u8
}

/// Values read from the THX V3 native API for a Kraken V4.
#[derive(Clone, Debug, PartialEq)]
pub struct ThxState {
    pub container_id: String,
    pub capture_endpoint: String,
    pub spatial_enabled: bool,
    pub render_bass_boost_enabled: bool,
    pub render_bass_boost_level: i32,
    pub render_normalization_enabled: bool,
    pub render_normalization_level: i32,
    pub render_voice_clarity_enabled: bool,
    pub render_voice_clarity_level: i32,
    pub mic_voice_clarity_enabled: bool,
    pub mic_voice_clarity_level: i32,
    pub mic_highpass_enabled: bool,
    pub mic_highpass_hz: f32,
    pub mic_preview_enabled: bool,
    pub noise_reduction_enabled: bool,
    /// Native THX level 10..=60 (UI 10..=100 uses Synapse scaling).
    pub noise_reduction_level: i32,
    pub normalization_enabled: bool,
    /// Native THX level 10..=100.
    pub normalization_level: i32,
    pub voice_gate_enabled: bool,
    pub voice_gate_db: f32,
}

impl ThxState {
    pub fn noise_reduction_ui(&self) -> u8 {
        noise_reduction_thx_to_ui(self.noise_reduction_level)
    }

    pub fn normalization_ui(&self) -> u8 {
        self.normalization_level.clamp(10, 100) as u8
    }

    pub fn sensitivity(&self) -> u8 {
        db_to_sensitivity(self.voice_gate_db)
    }

    pub fn summary(&self) -> String {
        format!(
            "THX V3 API (container {}, capture {}): THX Spatial Audio {}; bass boost {} at {}/100; sound normalization {} at {}/100; voice clarity {} at {}/100; mic voice clarity {} at {}/100; mic high-pass {} at {:.0} Hz; mic preview {}; mic noise cancellation {} at THX {} (UI {}/100); mic volume normalization {} at {}/100; mic sensitivity {}/5 (voice gate {}, {:.1} dB).",
            self.container_id,
            self.capture_endpoint,
            on_off(self.spatial_enabled),
            on_off(self.render_bass_boost_enabled),
            self.render_bass_boost_level.clamp(0, 100),
            on_off(self.render_normalization_enabled),
            self.render_normalization_level.clamp(0, 100),
            on_off(self.render_voice_clarity_enabled),
            self.render_voice_clarity_level.clamp(0, 100),
            on_off(self.mic_voice_clarity_enabled),
            self.mic_voice_clarity_level.clamp(0, 100),
            on_off(self.mic_highpass_enabled),
            self.mic_highpass_hz,
            on_off(self.mic_preview_enabled),
            on_off(self.noise_reduction_enabled),
            self.noise_reduction_level,
            self.noise_reduction_ui(),
            on_off(self.normalization_enabled),
            self.normalization_ui(),
            self.sensitivity(),
            on_off(self.voice_gate_enabled),
            self.voice_gate_db,
        )
    }
}

fn on_off(v: bool) -> &'static str {
    if v {
        "on"
    } else {
        "off"
    }
}

/// Resolve the THX container id for a Kraken V4 from Windows audio endpoints only. This does
/// not load the THX DLL and does not bind or open the capture endpoint.
pub fn thx_container(pid: u16) -> Result<String, String> {
    crate::driver::audio_endpoints::thx_endpoints(pid).map(|t| t.container_id)
}

/// Read THX Spatial Audio and microphone enhancement state through the THX V3 native API.
pub fn read_kraken_thx(pid: u16) -> Result<ThxState, String> {
    imp::read(pid)
}

/// Write THX Spatial Audio and microphone enhancement settings through the THX V3 native API
/// and compare every written value with a getter read-back from the same THX device.
pub fn apply_kraken_thx(pid: u16, audio: &AudioSettings) -> Result<String, String> {
    imp::apply(pid, audio, true, true, false)
}

/// Write only the THX playback (render) controls and read them back. The capture endpoint is
/// not bound and no microphone setter is called. Used by automatic queue/hotplug restore so
/// opening the app never changes microphone state.
pub fn apply_kraken_thx_render_only(pid: u16, audio: &AudioSettings) -> Result<String, String> {
    imp::apply(pid, audio, true, false, false)
}

/// Write only the THX capture (microphone) controls and read them back. No playback setter is
/// called, so the Mic tab Apply button cannot change THX Spatial Audio, bass boost, sound
/// normalization or voice clarity.
pub fn apply_kraken_thx_capture_only(pid: u16, audio: &AudioSettings) -> Result<String, String> {
    imp::apply(pid, audio, false, true, false)
}

/// Write only THX Spatial Audio (SetRenderSpatialProcessing) and read it back. Bass boost,
/// sound normalization, voice clarity, all capture controls and Windows endpoints are not
/// touched. Used by the Demo STEREO / THX SPATIAL AUDIO switch.
pub fn apply_kraken_thx_spatial_only(pid: u16, audio: &AudioSettings) -> Result<String, String> {
    imp::apply(pid, audio, true, false, true)
}

/// One THX control. Each variant writes only its own setter and reads back only that value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThxSetting {
    Spatial,
    BassBoost,
    BassBoostLevel,
    RenderNormalization,
    RenderNormalizationLevel,
    VoiceClarity,
    VoiceClarityLevel,
    MicClarity,
    MicClarityLevel,
    Highpass,
    HighpassHz,
    Preview,
    NoiseReduction,
    NoiseReductionLevel,
    MicNormalization,
    MicNormalizationLevel,
    VoiceGate,
    VoiceGateLevel,
}

impl ThxSetting {
    pub fn is_capture(self) -> bool {
        matches!(
            self,
            Self::MicClarity | Self::MicClarityLevel | Self::Highpass | Self::HighpassHz | Self::Preview
                | Self::NoiseReduction | Self::NoiseReductionLevel | Self::MicNormalization | Self::MicNormalizationLevel
                | Self::VoiceGate | Self::VoiceGateLevel
        )
    }
}

/// Write one THX control and read it back. No other THX control is touched. A capture control
/// binds the capture endpoint only if it is not already bound; render controls never bind it.
pub fn apply_kraken_thx_setting(pid: u16, audio: &AudioSettings, setting: ThxSetting) -> Result<String, String> {
    imp::apply_one(pid, audio, setting)
}

/// Release the THX V3 device binding and unload the native library before process exit.
pub fn shutdown() {
    imp::shutdown()
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn read(_pid: u16) -> Result<ThxState, String> {
        Err("THX V3 native API is only available on Windows.".into())
    }

    pub fn apply(_pid: u16, _audio: &AudioSettings, _apply_render: bool, _apply_capture: bool, _spatial_only: bool) -> Result<String, String> {
        Err("THX V3 native API is only available on Windows.".into())
    }

    pub fn apply_one(_pid: u16, _audio: &AudioSettings, _setting: ThxSetting) -> Result<String, String> {
        Err("THX V3 native API is only available on Windows.".into())
    }

    pub fn shutdown() {}
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashSet;
    use std::ffi::c_char;
    use std::ops::Deref;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type FnDeviceInit = unsafe extern "system" fn(*const c_char) -> bool;
    type FnDeviceTerminate = unsafe extern "system" fn(*const c_char);
    type FnSetCaptureDevice = unsafe extern "system" fn(*const c_char, *const c_char) -> bool;
    type FnBoolCid = unsafe extern "system" fn(*const c_char) -> bool;
    // Boolean arguments go as a zero-extended 32-bit 0/1 so a false value is never lost to
    // stale upper register bits (SetCapturePreview(false) read back as true with a Rust bool).
    type FnBoolCidBool = unsafe extern "system" fn(*const c_char, i32) -> bool;
    type FnIntCid = unsafe extern "system" fn(*const c_char) -> i32;
    type FnBoolCidInt = unsafe extern "system" fn(*const c_char, i32) -> bool;
    type FnFloatCid = unsafe extern "system" fn(*const c_char) -> f32;
    type FnBoolCidFloat = unsafe extern "system" fn(*const c_char, f32) -> bool;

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
            Err(format!("COM init for THX V3 failed: {hr:?}"))
        }
    }

    fn dll_path() -> Result<PathBuf, String> {
        let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set; cannot locate the THX V3 native library.")?;
        let dir = PathBuf::from(base)
            .join("Razer")
            .join("RazerAppEngine")
            .join("User Data")
            .join("Apps")
            .join("Common")
            .join("thxv3common");
        let fixed = dir.join("ThxV3Native_v1.1.42.1.dll");
        if fixed.is_file() {
            return Ok(fixed);
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("ThxV3Native_") && name.ends_with(".dll") {
                    return Ok(entry.path());
                }
            }
        }
        Err(format!(
            "THX V3 native library not found (expected ThxV3Native_v1.1.42.1.dll in {}). Install Razer Synapse with THX Spatial Audio and start it once.",
            dir.display()
        ))
    }

    struct Dll {
        module: HMODULE,
    }

    impl Drop for Dll {
        fn drop(&mut self) {
            unsafe { FreeLibrary(self.module) };
        }
    }

    impl Dll {
        fn load(path: &PathBuf) -> Result<Self, String> {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            let module = unsafe { LoadLibraryW(wide.as_ptr()) };
            if module.is_null() {
                return Err(format!("LoadLibraryW failed for THX V3 native library {}.", path.display()));
            }
            Ok(Self { module })
        }

        unsafe fn sym<T: Copy>(&self, name: &[u8]) -> Result<T, String> {
            let proc = GetProcAddress(self.module, name.as_ptr());
            match proc {
                Some(f) => Ok(std::mem::transmute_copy(&f)),
                None => {
                    let label = String::from_utf8_lossy(&name[..name.len().saturating_sub(1)]);
                    Err(format!("THX V3 native library has no {label} export."))
                }
            }
        }
    }

    struct Api {
        _dll: Dll,
        device_initialize: FnDeviceInit,
        device_terminate: FnDeviceTerminate,
        set_capture_device: FnSetCaptureDevice,
        get_spatial: FnBoolCid,
        set_spatial: FnBoolCidBool,
        get_bass: FnBoolCid,
        set_bass: FnBoolCidBool,
        get_bass_level: FnIntCid,
        set_bass_level: FnBoolCidInt,
        get_render_norm: FnBoolCid,
        set_render_norm: FnBoolCidBool,
        get_render_norm_level: FnIntCid,
        set_render_norm_level: FnBoolCidInt,
        get_clarity: FnBoolCid,
        set_clarity: FnBoolCidBool,
        get_clarity_level: FnIntCid,
        set_clarity_level: FnBoolCidInt,
        get_mic_clarity: FnBoolCid,
        set_mic_clarity: FnBoolCidBool,
        get_mic_clarity_level: FnIntCid,
        set_mic_clarity_level: FnBoolCidInt,
        get_highpass: FnBoolCid,
        set_highpass: FnBoolCidBool,
        get_highpass_hz: FnFloatCid,
        set_highpass_hz: FnBoolCidFloat,
        get_preview: FnBoolCid,
        set_preview: FnBoolCidBool,
        get_nr: FnBoolCid,
        set_nr: FnBoolCidBool,
        get_nr_level: FnIntCid,
        set_nr_level: FnBoolCidInt,
        get_norm: FnBoolCid,
        set_norm: FnBoolCidBool,
        get_norm_level: FnIntCid,
        set_norm_level: FnBoolCidInt,
        get_gate: FnBoolCid,
        set_gate: FnBoolCidBool,
        get_gate_db: FnFloatCid,
        set_gate_db: FnBoolCidFloat,
    }

    impl Api {
        fn open() -> Result<Self, String> {
            let path = dll_path()?;
            let dll = Dll::load(&path)?;
            unsafe {
                Ok(Self {
                    device_initialize: dll.sym(b"DeviceInitialize\0")?,
                    device_terminate: dll.sym(b"DeviceTerminate\0")?,
                    set_capture_device: dll.sym(b"SetCaptureDevice\0")?,
                    get_spatial: dll.sym(b"GetRenderSpatialProcessing\0")?,
                    set_spatial: dll.sym(b"SetRenderSpatialProcessing\0")?,
                    get_bass: dll.sym(b"GetRenderBassBoost\0")?,
                    set_bass: dll.sym(b"SetRenderBassBoost\0")?,
                    get_bass_level: dll.sym(b"GetRenderBassBoostLevel\0")?,
                    set_bass_level: dll.sym(b"SetRenderBassBoostLevel\0")?,
                    get_render_norm: dll.sym(b"GetRenderNormalization\0")?,
                    set_render_norm: dll.sym(b"SetRenderNormalization\0")?,
                    get_render_norm_level: dll.sym(b"GetRenderNormalizationLevel\0")?,
                    set_render_norm_level: dll.sym(b"SetRenderNormalizationLevel\0")?,
                    get_clarity: dll.sym(b"GetRenderVocalClarity\0")?,
                    set_clarity: dll.sym(b"SetRenderVocalClarity\0")?,
                    get_clarity_level: dll.sym(b"GetRenderVocalClarityLevel\0")?,
                    set_clarity_level: dll.sym(b"SetRenderVocalClarityLevel\0")?,
                    get_mic_clarity: dll.sym(b"GetCaptureVocalClarity\0")?,
                    set_mic_clarity: dll.sym(b"SetCaptureVocalClarity\0")?,
                    get_mic_clarity_level: dll.sym(b"GetCaptureVocalClarityLevel\0")?,
                    set_mic_clarity_level: dll.sym(b"SetCaptureVocalClarityLevel\0")?,
                    get_highpass: dll.sym(b"GetCaptureHighpass\0")?,
                    set_highpass: dll.sym(b"SetCaptureHighpass\0")?,
                    get_highpass_hz: dll.sym(b"GetCaptureHighpassLevel\0")?,
                    set_highpass_hz: dll.sym(b"SetCaptureHighpassLevel\0")?,
                    get_preview: dll.sym(b"GetCapturePreview\0")?,
                    set_preview: dll.sym(b"SetCapturePreview\0")?,
                    get_nr: dll.sym(b"GetCaptureNoiseReduction\0")?,
                    set_nr: dll.sym(b"SetCaptureNoiseReduction\0")?,
                    get_nr_level: dll.sym(b"GetCaptureNoiseReductionLevel\0")?,
                    set_nr_level: dll.sym(b"SetCaptureNoiseReductionLevel\0")?,
                    get_norm: dll.sym(b"GetCaptureNormalization\0")?,
                    set_norm: dll.sym(b"SetCaptureNormalization\0")?,
                    get_norm_level: dll.sym(b"GetCaptureNormalizationLevel\0")?,
                    set_norm_level: dll.sym(b"SetCaptureNormalizationLevel\0")?,
                    get_gate: dll.sym(b"GetCaptureVoiceGate\0")?,
                    set_gate: dll.sym(b"SetCaptureVoiceGate\0")?,
                    get_gate_db: dll.sym(b"GetCaptureVoiceGateLevel\0")?,
                    set_gate_db: dll.sym(b"SetCaptureVoiceGateLevel\0")?,
                    _dll: dll,
                })
            }
        }
    }

    /// The THX V3 DLL keeps one process-wide device binding. `DeviceTerminate` plus a second
    /// `DeviceInitialize`/`SetCaptureDevice` on the same DLL made the next `SetCaptureDevice`
    /// fail, so the DLL and its binding are kept for the whole process behind one lock. A
    /// capture binding that is already known is accepted when `SetCaptureDevice` returns false.
    struct GlobalThx {
        api: Api,
        capture_bound: HashSet<(String, String)>,
        initialized: HashSet<String>,
    }

    unsafe impl Send for Api {}

    // The result lives inside the mutex so `shutdown()` can take the loaded DLL out on exit.
    // Leaving the DLL loaded until process teardown made the THX DLL cleanup raise 0xc000000d
    // after `on_exit` when the GUI had read or written THX settings.
    static THX_GLOBAL: OnceLock<Mutex<Result<GlobalThx, String>>> = OnceLock::new();

    fn global_thx() -> &'static Mutex<Result<GlobalThx, String>> {
        THX_GLOBAL.get_or_init(|| {
            Mutex::new(Api::open().map(|api| GlobalThx { api, capture_bound: HashSet::new(), initialized: HashSet::new() }))
        })
    }

    /// Terminate the THX device binding and unload the native library before process exit.
    /// Safe to call when THX was never loaded or when another call already shut it down.
    pub fn shutdown() {
        let Some(lock) = THX_GLOBAL.get() else { return };
        if let Ok(mut guard) = lock.lock() {
            let old = std::mem::replace(&mut *guard, Err("THX V3 API is shut down.".into()));
            if let Ok(global) = old {
                for container in &global.initialized {
                    if let Ok(cid) = std::ffi::CString::new(container.as_str()) {
                        unsafe { (global.api.device_terminate)(cid.as_ptr()) };
                    }
                }
                drop(global);
            }
        }
    }

    struct Device {
        _com: ComGuard,
        global: MutexGuard<'static, Result<GlobalThx, String>>,
        cid: std::ffi::CString,
        container_id: String,
        capture_endpoint: String,
    }

    impl Deref for Device {
        type Target = GlobalThx;

        fn deref(&self) -> &Self::Target {
            self.global.as_ref().expect("THX V3 API is available while the device guard is held")
        }
    }

    impl Device {
        fn open(pid: u16, bind_capture: bool) -> Result<Self, String> {
            if !thx_supported_pid(pid) {
                return Err("THX V3 mapping is only implemented for Kraken V4 base models (0x056B wired, 0x056C dongle).".into());
            }
            let ids = crate::driver::audio_endpoints::thx_endpoints(pid)?;
            let _com = com_init()?;
            let global_lock = global_thx();
            let mut guard = global_lock.lock().map_err(|_| "THX V3 API lock is poisoned.".to_string())?;
            let cid = std::ffi::CString::new(ids.container_id.clone()).map_err(|_| "THX container id contains a NUL byte.".to_string())?;
            let entry = guard.as_mut().map_err(|err| err.clone())?;
            // Initialize each container once per process. Calling DeviceInitialize again on every
            // settings change re-initialized the capture path and made Windows/headset play the
            // "mic on" chime. The DLL keeps the binding for the whole process.
            if !entry.initialized.contains(&ids.container_id) {
                if !unsafe { (entry.api.device_initialize)(cid.as_ptr()) } {
                    return Err(format!("THX DeviceInitialize returned false for container {}.", ids.container_id));
                }
                entry.initialized.insert(ids.container_id.clone());
            }
            if bind_capture {
                let key = (ids.container_id.clone(), ids.capture_id.clone());
                if !entry.capture_bound.contains(&key) {
                    let capture = std::ffi::CString::new(ids.capture_id.clone()).map_err(|_| "THX capture endpoint id contains a NUL byte.".to_string())?;
                    let ok = unsafe { (entry.api.set_capture_device)(cid.as_ptr(), capture.as_ptr()) };
                    if !ok {
                        return Err(format!(
                            "THX SetCaptureDevice returned false for container {} and capture endpoint {}.",
                            ids.container_id, ids.capture_id
                        ));
                    }
                    entry.capture_bound.insert(key);
                }
            }
            Ok(Self {
                _com,
                global: guard,
                cid,
                container_id: ids.container_id,
                capture_endpoint: ids.capture_id,
            })
        }

        fn state(&self, include_mic: bool) -> ThxState {
            let cid = self.cid.as_ptr();
            let mut state = ThxState {
                container_id: self.container_id.clone(),
                capture_endpoint: self.capture_endpoint.clone(),
                spatial_enabled: unsafe { (self.api.get_spatial)(cid) },
                render_bass_boost_enabled: unsafe { (self.api.get_bass)(cid) },
                render_bass_boost_level: unsafe { (self.api.get_bass_level)(cid) },
                render_normalization_enabled: unsafe { (self.api.get_render_norm)(cid) },
                render_normalization_level: unsafe { (self.api.get_render_norm_level)(cid) },
                render_voice_clarity_enabled: unsafe { (self.api.get_clarity)(cid) },
                render_voice_clarity_level: unsafe { (self.api.get_clarity_level)(cid) },
                mic_voice_clarity_enabled: false,
                mic_voice_clarity_level: 0,
                mic_highpass_enabled: false,
                mic_highpass_hz: 0.0,
                mic_preview_enabled: false,
                noise_reduction_enabled: false,
                noise_reduction_level: 0,
                normalization_enabled: false,
                normalization_level: 0,
                voice_gate_enabled: false,
                voice_gate_db: 0.0,
            };
            if include_mic {
                state.mic_voice_clarity_enabled = unsafe { (self.api.get_mic_clarity)(cid) };
                state.mic_voice_clarity_level = unsafe { (self.api.get_mic_clarity_level)(cid) };
                state.mic_highpass_enabled = unsafe { (self.api.get_highpass)(cid) };
                state.mic_highpass_hz = unsafe { (self.api.get_highpass_hz)(cid) };
                state.mic_preview_enabled = unsafe { (self.api.get_preview)(cid) };
                state.noise_reduction_enabled = unsafe { (self.api.get_nr)(cid) };
                state.noise_reduction_level = unsafe { (self.api.get_nr_level)(cid) };
                state.normalization_enabled = unsafe { (self.api.get_norm)(cid) };
                state.normalization_level = unsafe { (self.api.get_norm_level)(cid) };
                state.voice_gate_enabled = unsafe { (self.api.get_gate)(cid) };
                state.voice_gate_db = unsafe { (self.api.get_gate_db)(cid) };
            }
            state
        }

        fn render_summary(&self) -> String {
            format!(
                "THX V3 render controls (container {}): THX Spatial Audio {}; bass boost {} at {}/100; sound normalization {} at {}/100; voice clarity {} at {}/100. Microphone capture controls were not changed.",
                self.container_id,
                on_off(unsafe { (self.api.get_spatial)(self.cid.as_ptr()) }),
                on_off(unsafe { (self.api.get_bass)(self.cid.as_ptr()) }),
                unsafe { (self.api.get_bass_level)(self.cid.as_ptr()) }.clamp(0, 100),
                on_off(unsafe { (self.api.get_render_norm)(self.cid.as_ptr()) }),
                unsafe { (self.api.get_render_norm_level)(self.cid.as_ptr()) }.clamp(0, 100),
                on_off(unsafe { (self.api.get_clarity)(self.cid.as_ptr()) }),
                unsafe { (self.api.get_clarity_level)(self.cid.as_ptr()) }.clamp(0, 100),
            )
        }
    }

    pub fn apply_one(pid: u16, audio: &AudioSettings, setting: ThxSetting) -> Result<String, String> {
        let dev = Device::open(pid, setting.is_capture())?;
        let cid = dev.cid.as_ptr();
        let api = &dev.api;
        let mut errors: Vec<String> = Vec::new();
        let mut label = String::new();
        match setting {
            ThxSetting::Spatial => {
                let want = audio.spatial_audio;
                if !unsafe { (api.set_spatial)(cid, i32::from(want)) } { errors.push("SetRenderSpatialProcessing returned false".into()); }
                let got = unsafe { (api.get_spatial)(cid) };
                if got != want { errors.push(format!("THX Spatial Audio read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("THX Spatial Audio {}", on_off(want));
            }
            ThxSetting::BassBoost => {
                let want = audio.bass_boost;
                if !unsafe { (api.set_bass)(cid, i32::from(want)) } { errors.push("SetRenderBassBoost returned false".into()); }
                let got = unsafe { (api.get_bass)(cid) };
                if got != want { errors.push(format!("bass boost read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("bass boost {}", on_off(want));
            }
            ThxSetting::BassBoostLevel => {
                let want = i32::from(audio.bass_boost_level.clamp(0, 100));
                if !unsafe { (api.set_bass_level)(cid, want) } { errors.push("SetRenderBassBoostLevel returned false".into()); }
                let got = unsafe { (api.get_bass_level)(cid) };
                if got != want { errors.push(format!("bass boost level read-back {got}, expected {want}")); }
                label = format!("bass boost level {want}/100");
            }
            ThxSetting::RenderNormalization => {
                let want = audio.sound_normalization;
                if !unsafe { (api.set_render_norm)(cid, i32::from(want)) } { errors.push("SetRenderNormalization returned false".into()); }
                let got = unsafe { (api.get_render_norm)(cid) };
                if got != want { errors.push(format!("sound normalization read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("sound normalization {}", on_off(want));
            }
            ThxSetting::RenderNormalizationLevel => {
                let want = i32::from(audio.sound_normalization_level.clamp(0, 100));
                if !unsafe { (api.set_render_norm_level)(cid, want) } { errors.push("SetRenderNormalizationLevel returned false".into()); }
                let got = unsafe { (api.get_render_norm_level)(cid) };
                if got != want { errors.push(format!("sound normalization level read-back {got}, expected {want}")); }
                label = format!("sound normalization level {want}/100");
            }
            ThxSetting::VoiceClarity => {
                let want = audio.voice_clarity;
                if !unsafe { (api.set_clarity)(cid, i32::from(want)) } { errors.push("SetRenderVocalClarity returned false".into()); }
                let got = unsafe { (api.get_clarity)(cid) };
                if got != want { errors.push(format!("voice clarity read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("voice clarity {}", on_off(want));
            }
            ThxSetting::VoiceClarityLevel => {
                let want = i32::from(audio.voice_clarity_level.clamp(0, 100));
                if !unsafe { (api.set_clarity_level)(cid, want) } { errors.push("SetRenderVocalClarityLevel returned false".into()); }
                let got = unsafe { (api.get_clarity_level)(cid) };
                if got != want { errors.push(format!("voice clarity level read-back {got}, expected {want}")); }
                label = format!("voice clarity level {want}/100");
            }
            ThxSetting::MicClarity => {
                let want = audio.mic_voice_clarity;
                if !unsafe { (api.set_mic_clarity)(cid, i32::from(want)) } { errors.push("SetCaptureVocalClarity returned false".into()); }
                let got = unsafe { (api.get_mic_clarity)(cid) };
                if got != want { errors.push(format!("mic voice clarity read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic voice clarity {}", on_off(want));
            }
            ThxSetting::MicClarityLevel => {
                let want = i32::from(audio.mic_voice_clarity_level.clamp(0, 100));
                if !unsafe { (api.set_mic_clarity_level)(cid, want) } { errors.push("SetCaptureVocalClarityLevel returned false".into()); }
                let got = unsafe { (api.get_mic_clarity_level)(cid) };
                if got != want { errors.push(format!("mic voice clarity level read-back {got}, expected {want}")); }
                label = format!("mic voice clarity level {want}/100");
            }
            ThxSetting::Highpass => {
                let want = audio.mic_highpass_filter;
                if !unsafe { (api.set_highpass)(cid, i32::from(want)) } { errors.push("SetCaptureHighpass returned false".into()); }
                let got = unsafe { (api.get_highpass)(cid) };
                if got != want { errors.push(format!("mic high-pass read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic high-pass {}", on_off(want));
            }
            ThxSetting::HighpassHz => {
                let want = f32::from(audio.mic_highpass_hz.clamp(20, 400));
                if !unsafe { (api.set_highpass_hz)(cid, want) } { errors.push("SetCaptureHighpassLevel returned false".into()); }
                let got = unsafe { (api.get_highpass_hz)(cid) };
                if (got - want).abs() > 0.5 { errors.push(format!("mic high-pass frequency read-back {got:.1} Hz, expected {want:.0} Hz")); }
                label = format!("mic high-pass frequency {want:.0} Hz");
            }
            ThxSetting::Preview => {
                let want = audio.mic_preview;
                if !unsafe { (api.set_preview)(cid, i32::from(want)) } { errors.push("SetCapturePreview returned false".into()); }
                let got = unsafe { (api.get_preview)(cid) };
                if got != want { errors.push(format!("mic preview read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic preview {}", on_off(want));
            }
            ThxSetting::NoiseReduction => {
                let want = audio.mic_ambient_noise_reduction;
                if !unsafe { (api.set_nr)(cid, i32::from(want)) } { errors.push("SetCaptureNoiseReduction returned false".into()); }
                let got = unsafe { (api.get_nr)(cid) };
                if got != want { errors.push(format!("mic noise cancellation read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic noise cancellation {}", on_off(want));
            }
            ThxSetting::NoiseReductionLevel => {
                let want = noise_reduction_ui_to_thx(audio.mic_anr_level.clamp(10, 100));
                if !unsafe { (api.set_nr_level)(cid, want) } { errors.push("SetCaptureNoiseReductionLevel returned false".into()); }
                let got = unsafe { (api.get_nr_level)(cid) };
                if got != want { errors.push(format!("mic noise cancellation level read-back {got}, expected {want}")); }
                label = format!("mic noise cancellation level {}/100", audio.mic_anr_level);
            }
            ThxSetting::MicNormalization => {
                let want = audio.mic_volume_normalization;
                if !unsafe { (api.set_norm)(cid, i32::from(want)) } { errors.push("SetCaptureNormalization returned false".into()); }
                let got = unsafe { (api.get_norm)(cid) };
                if got != want { errors.push(format!("mic volume normalization read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic volume normalization {}", on_off(want));
            }
            ThxSetting::MicNormalizationLevel => {
                let want = i32::from(audio.mic_volume_normalization_level.clamp(10, 100));
                if !unsafe { (api.set_norm_level)(cid, want) } { errors.push("SetCaptureNormalizationLevel returned false".into()); }
                let got = unsafe { (api.get_norm_level)(cid) };
                if got != want { errors.push(format!("mic volume normalization level read-back {got}, expected {want}")); }
                label = format!("mic volume normalization level {want}/100");
            }
            ThxSetting::VoiceGate => {
                let want = audio.mic_sensitivity_enabled;
                if !unsafe { (api.set_gate)(cid, i32::from(want)) } { errors.push("SetCaptureVoiceGate returned false".into()); }
                let got = unsafe { (api.get_gate)(cid) };
                if got != want { errors.push(format!("mic sensitivity voice gate read-back {}, expected {}", on_off(got), on_off(want))); }
                label = format!("mic sensitivity voice gate {}", on_off(want));
            }
            ThxSetting::VoiceGateLevel => {
                let want = sensitivity_to_db(audio.mic_sensitivity);
                if !unsafe { (api.set_gate_db)(cid, want) } { errors.push("SetCaptureVoiceGateLevel returned false".into()); }
                let got = unsafe { (api.get_gate_db)(cid) };
                if (got - want).abs() > 0.05 { errors.push(format!("mic sensitivity level read-back {got:.1} dB, expected {want:.1} dB")); }
                label = format!("mic sensitivity {}/5 ({want:.0} dB)", audio.mic_sensitivity);
            }
        }
        if !errors.is_empty() {
            return Err(format!("THX V3 API read-back failed: {}.", errors.join("; ")));
        }
        Ok(format!("THX V3 API {label} applied and read back; no other THX control was changed."))
    }

    pub fn read(pid: u16) -> Result<ThxState, String> {
        let dev = Device::open(pid, true)?;
        let state = dev.state(true);
        Ok(state)
    }

    pub fn apply(pid: u16, audio: &AudioSettings, apply_render: bool, apply_capture: bool, spatial_only: bool) -> Result<String, String> {
        let dev = Device::open(pid, apply_capture)?;
        let cid = dev.cid.as_ptr();
        let api = &dev.api;
        let mut errors: Vec<String> = Vec::new();

        if apply_render {
        let spatial = audio.spatial_audio;
        if !unsafe { (api.set_spatial)(cid, i32::from(spatial)) } {
            errors.push("SetRenderSpatialProcessing returned false".into());
        }
        let got = unsafe { (api.get_spatial)(cid) };
        if got != spatial {
            errors.push(format!("THX Spatial Audio read-back {}, expected {}", on_off(got), on_off(spatial)));
        }

        if !spatial_only {
        let bass_enabled = audio.bass_boost;
        let bass_level = i32::from(audio.bass_boost_level.clamp(0, 100));
        if !unsafe { (api.set_bass_level)(cid, bass_level) } {
            errors.push("SetRenderBassBoostLevel returned false".into());
        }
        if !unsafe { (api.set_bass)(cid, i32::from(bass_enabled)) } {
            errors.push("SetRenderBassBoost returned false".into());
        }
        let got_enabled = unsafe { (api.get_bass)(cid) };
        let got_level = unsafe { (api.get_bass_level)(cid) };
        if got_enabled != bass_enabled {
            errors.push(format!("bass boost read-back {}, expected {}", on_off(got_enabled), on_off(bass_enabled)));
        }
        if got_level != bass_level {
            errors.push(format!("bass boost level read-back {got_level}, expected {bass_level}"));
        }

        let rnorm_enabled = audio.sound_normalization;
        let rnorm_level = i32::from(audio.sound_normalization_level.clamp(0, 100));
        if !unsafe { (api.set_render_norm_level)(cid, rnorm_level) } {
            errors.push("SetRenderNormalizationLevel returned false".into());
        }
        if !unsafe { (api.set_render_norm)(cid, i32::from(rnorm_enabled)) } {
            errors.push("SetRenderNormalization returned false".into());
        }
        let got_enabled = unsafe { (api.get_render_norm)(cid) };
        let got_level = unsafe { (api.get_render_norm_level)(cid) };
        if got_enabled != rnorm_enabled {
            errors.push(format!("sound normalization read-back {}, expected {}", on_off(got_enabled), on_off(rnorm_enabled)));
        }
        if got_level != rnorm_level {
            errors.push(format!("sound normalization level read-back {got_level}, expected {rnorm_level}"));
        }

        let clarity_enabled = audio.voice_clarity;
        let clarity_level = i32::from(audio.voice_clarity_level.clamp(0, 100));
        if !unsafe { (api.set_clarity_level)(cid, clarity_level) } {
            errors.push("SetRenderVocalClarityLevel returned false".into());
        }
        if !unsafe { (api.set_clarity)(cid, i32::from(clarity_enabled)) } {
            errors.push("SetRenderVocalClarity returned false".into());
        }
        let got_enabled = unsafe { (api.get_clarity)(cid) };
        let got_level = unsafe { (api.get_clarity_level)(cid) };
        if got_enabled != clarity_enabled {
            errors.push(format!("voice clarity read-back {}, expected {}", on_off(got_enabled), on_off(clarity_enabled)));
        }
        if got_level != clarity_level {
            errors.push(format!("voice clarity level read-back {got_level}, expected {clarity_level}"));
        }
        }

        if !errors.is_empty() {
            return Err(format!("THX V3 API read-back failed: {}.", errors.join("; ")));
        }
        }
        if apply_capture {
            let mic_clarity_enabled = audio.mic_voice_clarity;
            let mic_clarity_level = i32::from(audio.mic_voice_clarity_level.clamp(0, 100));
            if !unsafe { (api.set_mic_clarity_level)(cid, mic_clarity_level) } {
                errors.push("SetCaptureVocalClarityLevel returned false".into());
            }
            if !unsafe { (api.set_mic_clarity)(cid, i32::from(mic_clarity_enabled)) } {
                errors.push("SetCaptureVocalClarity returned false".into());
            }
            let got_enabled = unsafe { (api.get_mic_clarity)(cid) };
            let got_level = unsafe { (api.get_mic_clarity_level)(cid) };
            if got_enabled != mic_clarity_enabled {
                errors.push(format!("mic voice clarity read-back {}, expected {}", on_off(got_enabled), on_off(mic_clarity_enabled)));
            }
            if got_level != mic_clarity_level {
                errors.push(format!("mic voice clarity level read-back {got_level}, expected {mic_clarity_level}"));
            }

            let hp_enabled = audio.mic_highpass_filter;
            let hp_hz = f32::from(audio.mic_highpass_hz.clamp(20, 400));
            if !unsafe { (api.set_highpass_hz)(cid, hp_hz) } {
                errors.push("SetCaptureHighpassLevel returned false".into());
            }
            if !unsafe { (api.set_highpass)(cid, i32::from(hp_enabled)) } {
                errors.push("SetCaptureHighpass returned false".into());
            }
            let got_enabled = unsafe { (api.get_highpass)(cid) };
            let got_hz = unsafe { (api.get_highpass_hz)(cid) };
            if got_enabled != hp_enabled {
                errors.push(format!("mic high-pass filter read-back {}, expected {}", on_off(got_enabled), on_off(hp_enabled)));
            }
            if (got_hz - hp_hz).abs() > 0.5 {
                errors.push(format!("mic high-pass frequency read-back {got_hz:.1} Hz, expected {hp_hz:.0} Hz"));
            }

            let preview = audio.mic_preview;
            if !unsafe { (api.set_preview)(cid, i32::from(preview)) } {
                errors.push("SetCapturePreview returned false".into());
            }
            let got_preview = unsafe { (api.get_preview)(cid) };
            if got_preview != preview {
                errors.push(format!("mic preview read-back {}, expected {}", on_off(got_preview), on_off(preview)));
            }

            let nr_ui = audio.mic_anr_level.clamp(10, 100);
            let nr_thx = noise_reduction_ui_to_thx(nr_ui);
            let nr_enabled = audio.mic_ambient_noise_reduction;
            if !unsafe { (api.set_nr_level)(cid, nr_thx) } {
                errors.push("SetCaptureNoiseReductionLevel returned false".into());
            }
            if !unsafe { (api.set_nr)(cid, i32::from(nr_enabled)) } {
                errors.push("SetCaptureNoiseReduction returned false".into());
            }
            let got_enabled = unsafe { (api.get_nr)(cid) };
            let got_level = unsafe { (api.get_nr_level)(cid) };
            if got_enabled != nr_enabled {
                errors.push(format!("mic noise cancellation read-back {}, expected {}", on_off(got_enabled), on_off(nr_enabled)));
            }
            if got_level != nr_thx {
                errors.push(format!("mic noise cancellation level read-back {got_level}, expected {nr_thx}"));
            }

            let norm_ui = audio.mic_volume_normalization_level.clamp(10, 100);
            let norm_level = i32::from(norm_ui);
            let norm_enabled = audio.mic_volume_normalization;
            if !unsafe { (api.set_norm_level)(cid, norm_level) } {
                errors.push("SetCaptureNormalizationLevel returned false".into());
            }
            if !unsafe { (api.set_norm)(cid, i32::from(norm_enabled)) } {
                errors.push("SetCaptureNormalization returned false".into());
            }
            let got_enabled = unsafe { (api.get_norm)(cid) };
            let got_level = unsafe { (api.get_norm_level)(cid) };
            if got_enabled != norm_enabled {
                errors.push(format!("mic volume normalization read-back {}, expected {}", on_off(got_enabled), on_off(norm_enabled)));
            }
            if got_level != norm_level {
                errors.push(format!("mic volume normalization level read-back {got_level}, expected {norm_level}"));
            }

            let gate_enabled = audio.mic_sensitivity_enabled;
            let gate_db = sensitivity_to_db(audio.mic_sensitivity);
            if !unsafe { (api.set_gate_db)(cid, gate_db) } {
                errors.push("SetCaptureVoiceGateLevel returned false".into());
            }
            if !unsafe { (api.set_gate)(cid, i32::from(gate_enabled)) } {
                errors.push("SetCaptureVoiceGate returned false".into());
            }
            let got_enabled = unsafe { (api.get_gate)(cid) };
            let got_db = unsafe { (api.get_gate_db)(cid) };
            if got_enabled != gate_enabled {
                errors.push(format!("mic sensitivity voice gate read-back {}, expected {}", on_off(got_enabled), on_off(gate_enabled)));
            }
            if (got_db - gate_db).abs() > 0.05 {
                errors.push(format!("mic sensitivity voice gate level read-back {got_db:.1} dB, expected {gate_db:.1} dB"));
            }
        }

        if !errors.is_empty() {
            return Err(format!("THX V3 API read-back failed: {}.", errors.join("; ")));
        }
        if spatial_only {
            return Ok(format!(
                "THX V3 API spatial control applied and read back: THX Spatial Audio {}. Bass boost, sound normalization, voice clarity and all microphone controls were not changed.",
                on_off(audio.spatial_audio)
            ));
        }
        match (apply_render, apply_capture) {
            (true, true) => {
                let state = dev.state(true);
                Ok(format!("THX V3 API applied and read back: {}.", state.summary()))
            }
            (true, false) => Ok(format!("THX V3 API playback controls applied and read back: {}.", dev.render_summary())),
            (false, true) => {
                let state = dev.state(true);
                Ok(format!(
                    "THX V3 API microphone controls applied and read back: mic vocal clarity {} at {}/100; high-pass {} at {:.0} Hz; mic preview {}; noise cancellation {} at THX {}/60; mic normalization {} at {}/100; voice gate {} at {:.0} dB. Playback controls were not changed.",
                    on_off(state.mic_voice_clarity_enabled), state.mic_voice_clarity_level,
                    on_off(state.mic_highpass_enabled), state.mic_highpass_hz,
                    on_off(state.mic_preview_enabled),
                    on_off(state.noise_reduction_enabled), state.noise_reduction_level,
                    on_off(state.normalization_enabled), state.normalization_level,
                    on_off(state.voice_gate_enabled), state.voice_gate_db,
                ))
            }
            (false, false) => Ok("No THX V3 controls were changed.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_reduction_scaling_matches_synapse_ui_and_thx_ranges() {
        assert_eq!(noise_reduction_ui_to_thx(10), 10);
        assert_eq!(noise_reduction_ui_to_thx(100), 60);
        assert_eq!(noise_reduction_ui_to_thx(55), 35);
        assert_eq!(noise_reduction_ui_to_thx(0), 10);
        assert_eq!(noise_reduction_ui_to_thx(255), 60);
        assert_eq!(noise_reduction_thx_to_ui(10), 10);
        assert_eq!(noise_reduction_thx_to_ui(60), 100);
        assert_eq!(noise_reduction_thx_to_ui(35), 55);
        assert_eq!(noise_reduction_thx_to_ui(0), 10);
        assert_eq!(noise_reduction_thx_to_ui(99), 100);
        for ui in 10..=100u8 {
            let round_trip = noise_reduction_thx_to_ui(noise_reduction_ui_to_thx(ui));
            assert!((round_trip as i32 - ui as i32).abs() <= 1, "ui {ui} -> {round_trip}");
        }
    }

    #[test]
    fn mic_sensitivity_maps_to_voice_gate_decibels() {
        assert_eq!(sensitivity_to_db(1), -60.0);
        assert_eq!(sensitivity_to_db(2), -50.0);
        assert_eq!(sensitivity_to_db(3), -40.0);
        assert_eq!(sensitivity_to_db(4), -30.0);
        assert_eq!(sensitivity_to_db(5), -20.0);
        assert_eq!(sensitivity_to_db(0), -60.0);
        assert_eq!(sensitivity_to_db(9), -20.0);
        for step in 1..=5u8 {
            assert_eq!(db_to_sensitivity(sensitivity_to_db(step)), step);
        }
        assert_eq!(db_to_sensitivity(-50.0), 2);
        assert_eq!(db_to_sensitivity(-45.0), 3);
        assert_eq!(db_to_sensitivity(-100.0), 1);
        assert_eq!(db_to_sensitivity(0.0), 5);
    }

    #[test]
    fn thx_mapping_is_limited_to_kraken_v4_base_models() {
        assert!(thx_supported_pid(0x056B));
        assert!(thx_supported_pid(0x056C));
        assert!(!thx_supported_pid(0x0567));
        assert!(!thx_supported_pid(0x0568));
        assert!(!thx_supported_pid(0x028D));
    }

    #[test]
    fn state_summary_reports_ui_and_native_units() {
        let state = ThxState {
            container_id: "{6B511AE0-A04A-5511-BA7E-069DF575B834}".into(),
            capture_endpoint: "{0.0.1.00000000}.{fe41fdda-e13e-4755-a0fe-0933bfdda385}".into(),
            spatial_enabled: true,
            render_bass_boost_enabled: true,
            render_bass_boost_level: 40,
            render_normalization_enabled: false,
            render_normalization_level: 0,
            render_voice_clarity_enabled: false,
            render_voice_clarity_level: 50,
            mic_voice_clarity_enabled: false,
            mic_voice_clarity_level: 100,
            mic_highpass_enabled: false,
            mic_highpass_hz: 200.0,
            mic_preview_enabled: false,
            noise_reduction_enabled: true,
            noise_reduction_level: 60,
            normalization_enabled: false,
            normalization_level: 100,
            voice_gate_enabled: false,
            voice_gate_db: -50.0,
        };
        let text = state.summary();
        assert!(text.contains("THX Spatial Audio on"), "{text}");
        assert!(text.contains("bass boost on at 40/100"), "{text}");
        assert!(text.contains("sound normalization off at 0/100"), "{text}");
        assert!(text.contains("voice clarity off at 50/100"), "{text}");
        assert!(text.contains("mic voice clarity off at 100/100"), "{text}");
        assert!(text.contains("mic high-pass off at 200 Hz"), "{text}");
        assert!(text.contains("mic preview off"), "{text}");
        assert!(text.contains("THX 60 (UI 100/100)"), "{text}");
        assert!(text.contains("normalization off at 100/100"), "{text}");
        assert!(text.contains("mic sensitivity 2/5 (voice gate off, -50.0 dB)"), "{text}");
        assert_eq!(state.noise_reduction_ui(), 100);
        assert_eq!(state.normalization_ui(), 100);
        assert_eq!(state.sensitivity(), 2);
    }
}
