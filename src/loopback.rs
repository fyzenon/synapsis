//! Round 17: WASAPI loopback capture of the Windows playback endpoint.
//!
//! On this PC no "Stereo Mix" or virtual loopback device exists, so game sound
//! is captured directly from the render endpoint that Windows plays through
//! (the default playback device) with `AUDCLNT_STREAMFLAGS_LOOPBACK`. The PCM
//! frames go into a RAM ring; on save the last N seconds are written to a
//! temporary WAV file in the data folder and muxed by ffmpeg as a separate AAC
//! track next to the video and the microphone track.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Seconds of PCM kept in RAM (longest clip length is 120 s plus slack).
const RING_SECONDS: usize = 130;

#[derive(Clone, Debug, Default)]
pub struct LoopInfo {
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub float: bool,
    pub block_align: u16,
    pub endpoint: String,
    pub error: Option<String>,
}

struct Ring {
    data: VecDeque<u8>,
    cap: usize,
    total: u64,
}

pub struct Loopback {
    ring: Arc<Mutex<Ring>>,
    info: Arc<Mutex<LoopInfo>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Loopback {
    /// Start loopback capture of the default Windows playback endpoint.
    /// Returns None when the endpoint cannot be opened; the reason is in `last_error`.
    /// Keeps RING_SECONDS (130 s) of PCM for clip game sound.
    pub fn start() -> Option<Loopback> {
        Loopback::start_seconds(RING_SECONDS)
    }

    /// Round 22: start loopback with a custom ring length in seconds. The
    /// visualizer only needs the last 40 ms, so it uses a 2 s ring (~0.8 MB).
    /// The ring is pre-sized to its cap so it never grows or doubles.
    pub fn start_seconds(ring_secs: usize) -> Option<Loopback> {
        let ring = Arc::new(Mutex::new(Ring { data: VecDeque::new(), cap: 1, total: 0 }));
        let info = Arc::new(Mutex::new(LoopInfo::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let r2 = Arc::clone(&ring);
        let i2 = Arc::clone(&info);
        let s2 = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("synapsis-loopback".into())
            .spawn(move || {
                // Round 21: a panic in the audio capture thread is logged and shown as a short
                // notice; the UI keeps running and the thread stops cleanly.
                let _ = crate::crash::guard_background("audio loopback thread", (), move || capture_thread(r2, i2, s2, ring_secs.max(1)));
            })
            .ok()?;
        // Give the thread a moment to open the endpoint and publish the format.
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            let ready = {
                let i = info.lock().ok()?;
                if i.error.is_some() {
                    false
                } else {
                    i.rate > 0
                }
            };
            if info.lock().ok()?.error.is_some() {
                return None;
            }
            if ready {
                return Some(Loopback { ring, info, stop, handle: Some(handle) });
            }
        }
        None
    }

    pub fn info(&self) -> LoopInfo {
        self.info.lock().map(|i| i.clone()).unwrap_or_default()
    }

    pub fn buffered_bytes(&self) -> usize {
        self.ring.lock().map(|r| r.data.len()).unwrap_or(0)
    }

    pub fn buffered_seconds(&self) -> f32 {
        let i = self.info();
        let bps = i.rate as usize * i.block_align.max(1) as usize;
        if bps == 0 {
            return 0.0;
        }
        self.buffered_bytes() as f32 / bps as f32
    }

    /// Last `secs` seconds of PCM (or all buffered PCM when shorter).
    pub fn snapshot_bytes(&self, secs: u32) -> Option<Vec<u8>> {
        let i = self.info();
        let bps = i.rate as usize * i.block_align.max(1) as usize;
        if bps == 0 {
            return None;
        }
        let want = bps * secs.clamp(1, 600) as usize;
        let r = self.ring.lock().ok()?;
        if r.data.is_empty() {
            return None;
        }
        let take = want.min(r.data.len());
        let skip = r.data.len() - take;
        Some(r.data.iter().skip(skip).copied().collect())
    }

    /// Round 22: copy only the last `want` bytes of PCM (used by the visualizer,
    /// which needs 2048 frames and not a whole second).
    pub fn snapshot_tail_bytes(&self, want: usize) -> Option<Vec<u8>> {
        let r = self.ring.lock().ok()?;
        if r.data.is_empty() {
            return None;
        }
        let take = want.min(r.data.len());
        let skip = r.data.len() - take;
        Some(r.data.range(skip..).copied().collect())
    }

    /// Write PCM as a WAV file (same format as the endpoint mix format).
    pub fn write_wav(&self, path: &std::path::Path, pcm: &[u8]) -> Result<(), String> {
        let i = self.info();
        let tag: u16 = if i.float { 3 } else { 1 };
        let block_align = i.block_align.max(1);
        let byte_rate = i.rate * block_align as u32;
        let mut out = Vec::with_capacity(44 + pcm.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + pcm.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&i.channels.to_le_bytes());
        out.extend_from_slice(&i.rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&i.bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        out.extend_from_slice(pcm);
        std::fs::write(path, &out).map_err(|e| format!("WAV write failed: {e}"))
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
fn capture_thread(ring: Arc<Mutex<Ring>>, info: Arc<Mutex<LoopInfo>>, stop: Arc<AtomicBool>, ring_secs: usize) {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

    let fail = |msg: String| {
        if let Ok(mut i) = info.lock() {
            i.error = Some(msg);
        }
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            fail(format!("COM init failed: {hr:?}"));
            return;
        }
    }
    struct Uninit;
    impl Drop for Uninit {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _uninit = Uninit;

    let enumerator: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(e) => e,
            Err(e) => {
                fail(format!("MMDeviceEnumerator failed: {e}"));
                return;
            }
        };
    let device = match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) } {
        Ok(d) => d,
        Err(e) => {
            fail(format!("No default playback endpoint: {e}"));
            return;
        }
    };
    let client: IAudioClient = match unsafe { device.Activate::<IAudioClient>(CLSCTX_ALL, None) } {
        Ok(c) => c,
        Err(e) => {
            fail(format!("Activate IAudioClient failed: {e}"));
            return;
        }
    };
    let mix = match unsafe { client.GetMixFormat() } {
        Ok(m) if !m.is_null() => m,
        Ok(_) => {
            fail("GetMixFormat returned null".into());
            return;
        }
        Err(e) => {
            fail(format!("GetMixFormat failed: {e}"));
            return;
        }
    };
    let (tag, channels, rate, block_align, bits) = unsafe {
        (
            (*mix).wFormatTag,
            (*mix).nChannels,
            (*mix).nSamplesPerSec,
            (*mix).nBlockAlign,
            (*mix).wBitsPerSample,
        )
    };
    let float = tag == 3 || (tag == 0xFFFE && bits == 32);
    {
        let mut i = match info.lock() {
            Ok(i) => i,
            Err(_) => return,
        };
        i.rate = rate;
        i.channels = channels;
        i.bits = bits;
        i.float = float;
        i.block_align = block_align;
        i.endpoint = "Default Windows playback endpoint".into();
        let bps = rate as usize * block_align.max(1) as usize;
        let mut r = match ring.lock() {
            Ok(r) => r,
            Err(_) => return,
        };
        // Round 22: pre-size the ring to its cap (rate x ring_secs) so it never
        // grows or doubles past the cap.
        r.cap = bps * ring_secs;
        r.data = VecDeque::with_capacity(r.cap);
    }
    // 1 second shared-mode buffer, loopback flag: Windows sends a copy of the
    // audio it plays to this client even when no capture device exists.
    let init = unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            10_000_000,
            0,
            mix,
            None,
        )
    };
    if let Err(e) = init {
        fail(format!("Loopback Initialize failed: {e}"));
        return;
    }
    let capture: IAudioCaptureClient = match unsafe { client.GetService::<IAudioCaptureClient>() } {
        Ok(c) => c,
        Err(e) => {
            fail(format!("GetService(IAudioCaptureClient) failed: {e}"));
            return;
        }
    };
    if let Err(e) = unsafe { client.Start() } {
        fail(format!("Loopback Start failed: {e}"));
        return;
    }
    while !stop.load(Ordering::SeqCst) {
        let mut next: u32 = match unsafe { capture.GetNextPacketSize() } {
            Ok(n) => n,
            Err(_) => break,
        };
        if next == 0 {
            // Round 22: 16 ms idle sleep instead of 8 ms halves wakeups while no
            // audio plays; 16 ms adds no audible delay to the capture.
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }
        while next > 0 {
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            if unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }.is_err() {
                break;
            }
            let bytes = frames as usize * block_align as usize;
            if let Ok(mut r) = ring.lock() {
                // Trim first so the pre-sized ring never reallocates.
                let len = r.data.len();
                if len + bytes > r.cap {
                    let drop_n = len + bytes - r.cap;
                    r.data.drain(..drop_n);
                }
                if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                    // Silent packet: keep timing by pushing zeros.
                    r.data.extend(std::iter::repeat(0u8).take(bytes));
                } else {
                    let slice = unsafe { std::slice::from_raw_parts(data, bytes) };
                    r.data.extend(slice);
                }
                r.total += bytes as u64;
            }
            let _ = unsafe { capture.ReleaseBuffer(frames) };
            next = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) => n,
                Err(_) => break,
            };
        }
    }
    let _ = unsafe { client.Stop() };
    if !mix.is_null() {
        unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(mix as *const core::ffi::c_void)) };
    }
}

/// Linux: capture the default PulseAudio/PipeWire sink monitor with ffmpeg (`-f pulse`).
/// The PCM is 48 kHz stereo s16le; the same RAM ring and WAV writer are used as on Windows.
#[cfg(target_os = "linux")]
fn capture_thread(ring: Arc<Mutex<Ring>>, info: Arc<Mutex<LoopInfo>>, stop: Arc<AtomicBool>, ring_secs: usize) {
    use std::io::Read;
    use std::process::{Command, Stdio};

    fn set_error(info: &Arc<Mutex<LoopInfo>>, msg: String) {
        if let Ok(mut i) = info.lock() {
            i.error = Some(msg);
        }
    }

    fn pactl(args: &[&str]) -> Option<String> {
        let out = Command::new("pactl").args(args).stdin(Stdio::null()).output().ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    let Some(ffmpeg) = crate::clipper::find_ffmpeg() else {
        set_error(&info, "Game sound loopback needs FFmpeg; set up FFmpeg on the Clips tab first.".into());
        return;
    };
    let Some(sources) = pactl(&["list", "short", "sources"]) else {
        set_error(&info, "PulseAudio/PipeWire is not reachable (pactl list short sources failed).".into());
        return;
    };
    let mut monitor: Option<String> = None;
    if let Some(sink) = pactl(&["get-default-sink"]) {
        let want = format!("{sink}.monitor");
        if sources.lines().any(|l| l.split_whitespace().nth(1) == Some(want.as_str())) {
            monitor = Some(want);
        }
    }
    if monitor.is_none() {
        monitor = sources
            .lines()
            .filter_map(|l| l.split_whitespace().nth(1))
            .find(|n| n.ends_with(".monitor"))
            .map(|s| s.to_string());
    }
    let Some(monitor) = monitor else {
        set_error(&info, "No PulseAudio/PipeWire monitor source was found (is a playback device available?).".into());
        return;
    };
    {
        let mut i = match info.lock() {
            Ok(i) => i,
            Err(_) => return,
        };
        i.rate = 48000;
        i.channels = 2;
        i.bits = 16;
        i.float = false;
        i.block_align = 4;
        i.endpoint = format!("PulseAudio/PipeWire monitor {monitor} (ffmpeg -f pulse)");
        i.error = None;
    }
    let cap = 48000usize * 4 * ring_secs.max(1);
    if let Ok(mut r) = ring.lock() {
        r.cap = cap;
        r.data = VecDeque::with_capacity(cap.min(64 * 1024 * 1024));
    }
    let mut child = match Command::new(&ffmpeg)
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-f", "pulse", "-i", &monitor, "-f", "s16le", "-ac", "2", "-ar", "48000", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            set_error(&info, format!("ffmpeg did not start for the game sound loopback: {e}."));
            return;
        }
    };
    let mut stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            set_error(&info, "ffmpeg has no stdout pipe for the loopback.".into());
            return;
        }
    };
    let mut buf = vec![0u8; 32 * 1024];
    let mut got_audio = false;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        match stdout.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                got_audio = true;
                if let Ok(mut r) = ring.lock() {
                    let len = r.data.len();
                    if len + n > r.cap {
                        let drop_n = len + n - r.cap;
                        r.data.drain(..drop_n);
                    }
                    r.data.extend(&buf[..n]);
                    r.total += n as u64;
                }
            }
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if !got_audio && !stop.load(Ordering::SeqCst) {
        set_error(&info, format!("ffmpeg could not record the PulseAudio/PipeWire monitor source '{monitor}'."));
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn capture_thread(_ring: Arc<Mutex<Ring>>, info: Arc<Mutex<LoopInfo>>, _stop: Arc<AtomicBool>, _ring_secs: usize) {
    if let Ok(mut i) = info.lock() {
        i.error = Some("Audio loopback is only implemented on Windows and Linux.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_valid_riff_pcm16() {
        let ring = Arc::new(Mutex::new(Ring { data: VecDeque::new(), cap: 1, total: 0 }));
        let info = Arc::new(Mutex::new(LoopInfo {
            rate: 48000,
            channels: 2,
            bits: 16,
            float: false,
            block_align: 4,
            endpoint: "test".into(),
            error: None,
        }));
        let lb = Loopback { ring, info, stop: Arc::new(AtomicBool::new(false)), handle: None };
        let pcm = vec![0u8; 4800];
        let p = std::env::temp_dir().join("synapsis-loopback-test.wav");
        lb.write_wav(&p, &pcm).expect("write wav");
        let bytes = std::fs::read(&p).expect("read wav");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([bytes[20..22][0], bytes[20..22][1]]), 1);
        assert_eq!(u32::from_le_bytes([bytes[24..28][0], bytes[24..28][1], bytes[24..28][2], bytes[24..28][3]]), 48000);
        assert_eq!(bytes.len(), 44 + pcm.len());
        let _ = std::fs::remove_file(p);
    }
}
