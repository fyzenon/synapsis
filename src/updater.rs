//! Built-in updater for the public GitHub repository fyzenon/synapsis.
//!
//! Security rules:
//! - Release metadata comes only from https://api.github.com/repos/fyzenon/synapsis/releases/latest
//! - Download URLs must be https://github.com/fyzenon/synapsis/releases/download/...
//! - On Windows the release must include synapsis.exe from the same release. On Linux the
//!   release must include a `synapsis-*-x86_64.AppImage` asset. A Windows build never looks at
//!   the AppImage; a Linux build never looks at the exe.
//! - Release files are only the binaries. The SHA-256 of each release file is printed at the
//!   bottom of the release notes (for example "`synapsis.exe` SHA-256: `<64 hex>`"). The
//!   GitHub asset digest and a legacy `.sha256` asset are fallbacks when a release has them;
//!   a release with no checksum at all is refused.
//! - The downloaded file must be the right kind (MZ on Windows, ELF on Linux) and its SHA-256
//!   must match the release checksum. A mismatch is refused and the installed app stays unchanged.
//! - The binaries are unsigned; the release checksum is the integrity check, and no other source
//!   is used.
//!
//! Linux install flow: Synapsis downloads the new AppImage into the folder of the running
//! AppImage (the `APPIMAGE` environment variable), verifies its SHA-256, keeps the executable
//! bit, moves the old file to `<name>.old` as a backup, moves the new file into place, checks
//! the written file again, and starts a small helper that waits for this process to exit,
//! removes the backup and starts the new AppImage. If the folder or file cannot be written,
//! the error says plainly to download the new AppImage and run it by hand. When Synapsis does
//! not run from an AppImage (no `APPIMAGE` variable, for example a development build), the
//! update is refused with the same plain instruction. `APPIMAGE_EXTRACT_AND_RUN=1` runs are
//! safe too: the file on disk is replaced the same way and the restarted process runs the new
//! AppImage normally.

use crate::core::state::APP_VERSION;

pub const REPO_OWNER: &str = "fyzenon";
pub const REPO_NAME: &str = "synapsis";
pub const RELEASE_API_URL: &str = "https://api.github.com/repos/fyzenon/synapsis/releases/latest";
pub const ASSET_EXE: &str = "synapsis.exe";
pub const ASSET_SHA: &str = "synapsis.exe.sha256";
pub const ASSET_APPIMAGE_SHA_SUFFIX: &str = ".sha256";
pub const RELEASES_PAGE: &str = "https://github.com/fyzenon/synapsis/releases";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetKind {
    /// Windows: synapsis.exe
    Exe,
    /// Linux: synapsis-<version>-x86_64.AppImage
    AppImage,
}

impl AssetKind {
    pub fn for_this_os() -> Self {
        if cfg!(windows) {
            AssetKind::Exe
        } else {
            AssetKind::AppImage
        }
    }

    pub fn matches(self, name: &str) -> bool {
        match self {
            AssetKind::Exe => name == ASSET_EXE,
            AssetKind::AppImage => {
                name.starts_with("synapsis-") && name.ends_with("-x86_64.AppImage") && !name.contains('/')
            }
        }
    }

    pub fn sha_matches(self, name: &str) -> bool {
        match self {
            AssetKind::Exe => name == ASSET_SHA,
            AssetKind::AppImage => name
                .strip_suffix(ASSET_APPIMAGE_SHA_SUFFIX)
                .map(|base| self.matches(base))
                .unwrap_or(false),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Exe => "synapsis.exe",
            AssetKind::AppImage => "synapsis-*-x86_64.AppImage",
        }
    }
}

#[derive(Clone, Debug)]
pub struct UpdateMsg {
    pub manual: bool,
    pub result: Result<(String, bool), String>,
    /// True when an update was downloaded, verified and the restart helper was started.
    pub restart: bool,
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub tag: String,
    pub asset_url: String,
    /// Legacy `.sha256` checksum asset, when the release has one.
    pub sha_url: Option<String>,
    /// Expected SHA-256 from the release notes (or the GitHub asset digest); empty when only
    /// a legacy `.sha256` asset is available and it must be downloaded at install time.
    pub expected_sha: String,
    pub asset_name: String,
    pub asset_size: u64,
    pub notes: String,
}

// ---------------------------------------------------------------------------
// Version helpers
// ---------------------------------------------------------------------------

pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    let t = text.trim().trim_start_matches(['v', 'V']);
    let core = t.split(['-', '+']).next().unwrap_or(t);
    if core.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for part in core.split('.') {
        out.push(part.parse::<u64>().ok()?);
    }
    Some(out)
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    let (Some(a), Some(b)) = (parse_version(remote), parse_version(current)) else {
        return false;
    };
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// Parse the first 64 hex digits from a checksum file line ("<hex>  synapsis.exe" or just "<hex>").
pub fn parse_sha_file(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let hex: String = lower
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|part| part.len() == 64)
        .unwrap_or("")
        .to_string();
    if hex.len() == 64 {
        Some(hex)
    } else {
        None
    }
}

/// Parse the expected SHA-256 for a release file from the release notes. Release notes put
/// the checksum of each release file at the bottom, for example:
/// `synapsis.exe` SHA-256: `7c1b...` (14,382,080 bytes)
/// The asset name must stand alone (so `synapsis.exe.sha256` does not match `synapsis.exe`),
/// the line must name SHA-256 and the checksum must be 64 hex digits.
pub fn parse_sha_from_notes(asset_name: &str, notes: &str) -> Option<String> {
    if asset_name.is_empty() {
        return None;
    }
    let boundary = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-';
    for line in notes.lines() {
        let mut from = 0usize;
        while from < line.len() {
            let Some(rel) = line[from..].find(asset_name) else { break };
            let start = from + rel;
            let end = start + asset_name.len();
            let before_ok = line[..start].chars().next_back().map(|c| !boundary(c)).unwrap_or(true);
            let after_ok = line[end..].chars().next().map(|c| !boundary(c)).unwrap_or(true);
            if before_ok && after_ok {
                let rest = &line[end..];
                let lower = rest.to_ascii_lowercase();
                let label = lower.find("sha-256").map(|i| (i, 7)).or_else(|| lower.find("sha256").map(|i| (i, 6)));
                if let Some((i, n)) = label {
                    let after_label = &rest[i + n..];
                    let body = after_label.split_once(':').map(|(_, b)| b).unwrap_or(after_label);
                    for tok in body.split(|c: char| !c.is_ascii_hexdigit()) {
                        if tok.len() == 64 {
                            return Some(tok.to_ascii_lowercase());
                        }
                    }
                }
            }
            from = end.max(start + 1);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Release URL validation
// ---------------------------------------------------------------------------

pub fn validate_asset_url(url: &str) -> Result<(), String> {
    let prefix = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/download/");
    if !url.starts_with(&prefix) {
        return Err(format!("Refused update: URL is not a {REPO_OWNER}/{REPO_NAME} release download ({url})."));
    }
    let rest = &url[prefix.len()..];
    if rest.is_empty() || rest.contains("..") || rest.contains('\\') || rest.contains('@') {
        return Err("Refused update: release asset path is not valid.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HTTP: WinHTTP on Windows, system curl (wget fallback) on Linux
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(crate) fn http_get(url: &str) -> Result<Vec<u8>, String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Networking::WinHttp::*;
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("Refused non-HTTPS URL: {url}"))?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') {
        return Err("URL host is not valid.".into());
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide("Synapsis-Updater");
    let host_w = wide(host);
    let path_w = wide(path);
    let headers_w = wide("User-Agent: Synapsis-Updater\r\nAccept: application/vnd.github+json\r\nAccept: application/octet-stream\r\n");
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null_mut(),
            null_mut(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed.".into());
        }
        // Bound every phase so a dead connection cannot hang the caller forever: DNS 10 s,
        // connect 15 s, send 30 s, receive 30 s.
        WinHttpSetTimeouts(session, 10_000, 15_000, 30_000, 30_000);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed.".into());
        }
        let req = WinHttpOpenRequest(
            connect,
            wide("GET").as_ptr(),
            path_w.as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed.".into());
        }
        // GitHub asset downloads redirect to a signed storage URL. Follow redirects only
        // after the caller checked the initial release URL.
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        WinHttpSetOption(
            req,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &policy as *const u32 as *const core::ffi::c_void,
            4,
        );
        let sent = WinHttpSendRequest(req, headers_w.as_ptr(), u32::MAX, null_mut(), 0, 0, 0);
        if sent == 0 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err(format!("Network request failed for {host}."));
        }
        if WinHttpReceiveResponse(req, null_mut()) == 0 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err(format!("No response from {host}."));
        }
        let mut status: u32 = 0;
        let mut status_len: u32 = 4;
        let ok_status = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null_mut(),
            &mut status as *mut u32 as *mut core::ffi::c_void,
            &mut status_len,
            null_mut(),
        );
        if ok_status == 0 || status != 200 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err(format!("{host} returned HTTP status {status}."));
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            let mut read: u32 = 0;
            let r = WinHttpReadData(req, buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len() as u32, &mut read);
            if r == 0 {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                return Err("Network read failed.".into());
            }
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > 400 * 1024 * 1024 {
                WinHttpCloseHandle(req);
                WinHttpCloseHandle(connect);
                WinHttpCloseHandle(session);
                return Err("Download is too large.".into());
            }
        }
        WinHttpCloseHandle(req);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        Ok(out)
    }
}

/// Windows: plain text for a WinHTTP error code (GetLastError after a failed WinHTTP call).
#[cfg(windows)]
fn winhttp_error_text(code: u32) -> String {
    use windows_sys::Win32::Networking::WinHttp::*;
    match code {
        ERROR_WINHTTP_TIMEOUT => "the server stopped sending data (timed out)".into(),
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "the address could not be found (DNS lookup failed)".into(),
        ERROR_WINHTTP_CANNOT_CONNECT => "cannot connect to the server".into(),
        ERROR_WINHTTP_CONNECTION_ERROR => "the connection was lost".into(),
        ERROR_WINHTTP_INVALID_SERVER_RESPONSE => "the server sent an invalid response".into(),
        ERROR_WINHTTP_SECURE_FAILURE => "the HTTPS certificate check failed".into(),
        ERROR_WINHTTP_OPERATION_CANCELLED => "the download was cancelled".into(),
        _ => format!("network error {code}"),
    }
}

/// Windows: HTTPS download of a large file (the FFmpeg ZIP) written straight to `dest`.
/// `on_progress` gets the bytes written so far and the total size from Content-Length (0 when
/// the server sends no size); it returns false to cancel. `cancel` is also polled every 60 ms
/// by a watchdog thread that closes the request handle, so Cancel aborts even a blocked call
/// (TLS handshake, response headers, a stalled read) at once. Explicit timeouts bound DNS
/// (10 s), connect (15 s), send (30 s) and every read / the response headers (`idle`), so a
/// stalled server fails with a clear error and the caller can try the next source. The partial
/// file is removed on error or cancel. Returns the number of bytes written.
#[cfg(windows)]
pub(crate) fn http_download(
    url: &str,
    dest: &std::path::Path,
    idle: std::time::Duration,
    cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    on_progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<u64, String> {
    use std::io::Write;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use windows_sys::Win32::Networking::WinHttp::*;
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("Refused non-HTTPS URL: {url}"))?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') {
        return Err("URL host is not valid.".into());
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let idle_ms: i32 = idle.as_millis().clamp(1000, 120_000) as i32;
    let agent = wide("Synapsis-Updater");
    let host_w = wide(host);
    let path_w = wide(path);
    let headers_w = wide("User-Agent: Synapsis-Updater\r\nAccept: application/vnd.github+json\r\nAccept: application/octet-stream\r\n");
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null_mut(),
            null_mut(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed.".into());
        }
        WinHttpSetTimeouts(session, 10_000, 15_000, 30_000, idle_ms);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err(format!("Cannot connect to {host}."));
        }
        let req = WinHttpOpenRequest(
            connect,
            wide("GET").as_ptr(),
            path_w.as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed.".into());
        }
        let error_code = || std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        let is_cancelled = |code: u32| code == ERROR_WINHTTP_OPERATION_CANCELLED;
        // Cancel watchdog: a blocked WinHTTP call (TLS handshake, response headers, a stalled
        // read) cannot see the Cancel button, so this thread closes the request handle to abort
        // the pending call (it then returns error 12017). While data is flowing, on_progress
        // stops the download between chunks instead. The handle is closed exactly once: both
        // sides claim it with this flag.
        let req_closed = Arc::new(AtomicBool::new(false));
        let watchdog_done = Arc::new(AtomicBool::new(false));
        let req_addr = req as usize;
        let closed_wd = req_closed.clone();
        let done_wd = watchdog_done.clone();
        let cancel_wd = cancel.clone();
        let mut watchdog = std::thread::Builder::new()
            .name("synapsis-download-cancel".into())
            .spawn(move || loop {
                if done_wd.load(Ordering::Acquire) {
                    break;
                }
                if cancel_wd.load(Ordering::Relaxed) {
                    if !done_wd.load(Ordering::Acquire)
                        && closed_wd.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
                    {
                        WinHttpCloseHandle(req_addr as *mut core::ffi::c_void);
                    }
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            })
            .ok();
        let mut close = || {
            watchdog_done.store(true, Ordering::Release);
            if let Some(h) = watchdog.take() {
                let _ = h.join();
            }
            if req_closed.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                WinHttpCloseHandle(req);
            }
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
        };
        // GitHub asset downloads redirect to a signed storage URL.
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        WinHttpSetOption(req, WINHTTP_OPTION_REDIRECT_POLICY, &policy as *const u32 as *const core::ffi::c_void, 4);
        let header_timeout: u32 = idle_ms as u32;
        WinHttpSetOption(req, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, &header_timeout as *const u32 as *const core::ffi::c_void, 4);
        if WinHttpSendRequest(req, headers_w.as_ptr(), u32::MAX, null_mut(), 0, 0, 0) == 0 {
            let code = error_code();
            close();
            if is_cancelled(code) {
                return Err("Download cancelled.".into());
            }
            return Err(format!("Download from {host} failed: {}.", winhttp_error_text(code)));
        }
        if WinHttpReceiveResponse(req, null_mut()) == 0 {
            let code = error_code();
            close();
            if is_cancelled(code) {
                return Err("Download cancelled.".into());
            }
            return Err(format!("Download from {host} failed: {}.", winhttp_error_text(code)));
        }
        let mut status: u32 = 0;
        let mut status_len: u32 = 4;
        let ok_status = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null_mut(),
            &mut status as *mut u32 as *mut core::ffi::c_void,
            &mut status_len,
            null_mut(),
        );
        if ok_status == 0 || status != 200 {
            close();
            return Err(format!("Download from {host} failed: HTTP status {status}."));
        }
        let mut total: u64 = 0;
        let mut total_len: u32 = 8;
        if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64,
            null_mut(),
            &mut total as *mut u64 as *mut core::ffi::c_void,
            &mut total_len,
            null_mut(),
        ) == 0
        {
            total = 0;
        }
        let mut file = match std::fs::File::create(dest) {
            Ok(f) => f,
            Err(e) => {
                close();
                return Err(format!("Cannot create {}: {e}.", dest.display()));
            }
        };
        if !on_progress(0, total) {
            drop(file);
            close();
            let _ = std::fs::remove_file(dest);
            return Err("Download cancelled.".into());
        }
        let mut done: u64 = 0;
        let mut buf = vec![0u8; 65536];
        loop {
            let mut read: u32 = 0;
            let r = WinHttpReadData(req, buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len() as u32, &mut read);
            if r == 0 {
                let code = error_code();
                drop(file);
                close();
                let _ = std::fs::remove_file(dest);
                if is_cancelled(code) {
                    return Err("Download cancelled.".into());
                }
                return Err(format!("Download from {host} failed after {done} bytes: {}.", winhttp_error_text(code)));
            }
            if read == 0 {
                break;
            }
            if let Err(e) = file.write_all(&buf[..read as usize]) {
                drop(file);
                close();
                let _ = std::fs::remove_file(dest);
                return Err(format!("Cannot write {}: {e}.", dest.display()));
            }
            done += read as u64;
            if done > 400 * 1024 * 1024 {
                drop(file);
                close();
                let _ = std::fs::remove_file(dest);
                return Err("Download is too large.".into());
            }
            if !on_progress(done, total) {
                drop(file);
                close();
                let _ = std::fs::remove_file(dest);
                return Err("Download cancelled.".into());
            }
        }
        drop(file);
        close();
        Ok(done)
    }
}

#[cfg(target_os = "linux")]
mod linux_http {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    fn have_curl() -> bool {
        static HAVE: OnceLock<bool> = OnceLock::new();
        *HAVE.get_or_init(|| {
            Command::new("curl")
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        })
    }

    fn have_wget() -> bool {
        static HAVE: OnceLock<bool> = OnceLock::new();
        *HAVE.get_or_init(|| {
            Command::new("wget")
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        })
    }

    fn stderr_line(stderr: &[u8]) -> String {
        let text = String::from_utf8_lossy(stderr);
        let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
        if line.len() > 200 {
            line[..200].to_string()
        } else {
            line
        }
    }

    fn run_to_stdout(mut cmd: Command, tool: &str) -> Result<Vec<u8>, String> {
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let out = cmd.output().map_err(|e| format!("{tool} did not start: {e}"))?;
        if !out.status.success() {
            let err = stderr_line(&out.stderr);
            return Err(if err.is_empty() {
                format!("{tool} failed ({}).", out.status)
            } else {
                format!("{tool} failed: {err}")
            });
        }
        Ok(out.stdout)
    }

    /// Run a download tool that writes `dest`, reporting the file size while it runs. The
    /// callback returns false to cancel (the tool is killed and the partial file removed).
    fn run_to_file(
        mut cmd: Command,
        tool: &str,
        dest: &Path,
        on_progress: &mut dyn FnMut(u64, u64) -> bool,
    ) -> Result<(), String> {
        use std::io::Read;
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("{tool} did not start: {e}"))?;
        let mut stderr = child.stderr.take();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        return Ok(());
                    }
                    let mut err = Vec::new();
                    if let Some(s) = stderr.as_mut() {
                        let _ = s.read_to_end(&mut err);
                    }
                    let _ = std::fs::remove_file(dest);
                    let line = stderr_line(&err);
                    return Err(if line.is_empty() {
                        format!("{tool} failed ({}).", status)
                    } else {
                        format!("{tool} failed: {line}")
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(dest);
                    return Err(format!("{tool} failed: {e}"));
                }
            }
            let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            if !on_progress(len, 0) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(dest);
                return Err("Download cancelled.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// HTTPS GET into memory. Uses the system curl (LibreSSL/OpenSSL system trust store),
    /// with wget as the fallback. No other network tool or TLS library is used.
    pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
        if have_curl() {
            let mut cmd = Command::new("curl");
            cmd.args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--max-time",
                "90",
                "--max-filesize",
                "419430400",
                "--proto",
                "=https",
                "--user-agent",
                "Synapsis-Updater",
                "--header",
                "Accept: application/vnd.github+json",
                "--header",
                "Accept: application/octet-stream",
                url,
            ]);
            return run_to_stdout(cmd, "curl");
        }
        if have_wget() {
            let mut cmd = Command::new("wget");
            cmd.args([
                "--quiet",
                "--timeout=30",
                "--max-redirect=8",
                "--user-agent=Synapsis-Updater",
                "--header=Accept: application/vnd.github+json",
                "--header=Accept: application/octet-stream",
                "-O",
                "-",
                url,
            ]);
            return run_to_stdout(cmd, "wget");
        }
        Err("neither curl nor wget was found on PATH; install one of them to use the updater".into())
    }

    /// HTTPS GET of a large file (the FFmpeg build) straight to `dest`. `on_progress` gets the
    /// bytes written so far and 0 (no total); it returns false to cancel. curl aborts a
    /// connection that stays below 1 KB/s for 20 s, so a stalled server fails and the caller
    /// can try the next source.
    pub fn download(url: &str, dest: &Path, on_progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), String> {
        if have_curl() {
            let mut cmd = Command::new("curl");
            cmd.args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--retry",
                "1",
                "--connect-timeout",
                "20",
                "--speed-limit",
                "1024",
                "--speed-time",
                "20",
                "--max-time",
                "1800",
                "--max-filesize",
                "419430400",
                "--proto",
                "=https",
                "--user-agent",
                "Synapsis-Updater",
                "-o",
            ])
            .arg(dest)
            .arg(url);
            return run_to_file(cmd, "curl", dest, on_progress);
        }
        if have_wget() {
            let mut cmd = Command::new("wget");
            cmd.args(["--quiet", "--timeout=30", "--tries=2", "--max-redirect=8", "--user-agent=Synapsis-Updater", "-O"])
                .arg(dest)
                .arg(url);
            let res = run_to_file(cmd, "wget", dest, on_progress);
            if res.is_ok() {
                if let Ok(m) = std::fs::metadata(dest) {
                    if m.len() > 400 * 1024 * 1024 {
                        let _ = std::fs::remove_file(dest);
                        return Err("Download is too large.".into());
                    }
                }
            }
            return res;
        }
        Err("neither curl nor wget was found on PATH; install one of them to use the updater".into())
    }

    /// Write bytes to a file with fsync (used by the FFmpeg installer too).
    pub fn write_file_synced(path: &Path, bytes: &[u8]) -> Result<(), String> {
        let mut f = std::fs::File::create(path).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
        f.write_all(bytes).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
        f.sync_all().map_err(|e| format!("Cannot flush {}: {e}", path.display()))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn http_get(url: &str) -> Result<Vec<u8>, String> {
    linux_http::get_bytes(url)
}

/// Linux: HTTPS download of a large file to `dest` with curl (wget fallback). `on_progress`
/// gets (bytes written, 0); it returns false to cancel.
#[cfg(target_os = "linux")]
pub(crate) fn download_file(
    url: &str,
    dest: &std::path::Path,
    on_progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    linux_http::download(url, dest, on_progress)
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn http_get(_url: &str) -> Result<Vec<u8>, String> {
    Err("Updates are supported on Windows and Linux only.".into())
}

// ---------------------------------------------------------------------------
// Release lookup
// ---------------------------------------------------------------------------

/// Parse a GitHub release JSON for one asset kind. On Windows `synapsis.exe` is required; on
/// Linux a `synapsis-*-x86_64.AppImage` is required (when the release has none, the error
/// says so clearly). The expected SHA-256 comes from the SHA-256 line at the bottom of the
/// release notes, else the GitHub asset digest, else a legacy `.sha256` asset.
pub fn parse_release_json_for(kind: AssetKind, body: &str) -> Result<ReleaseInfo, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| format!("Release JSON is not valid: {e}"))?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
    if parse_version(&tag).is_none() {
        return Err("Latest release has no valid tag name.".into());
    }
    let full_body = v.get("body").and_then(|b| b.as_str()).unwrap_or("");
    let notes = full_body.chars().take(600).collect::<String>();
    let assets = v.get("assets").and_then(|a| a.as_array()).ok_or_else(|| "Latest release has no assets.".to_string())?;
    let mut asset_url: Option<String> = None;
    let mut asset_name = String::new();
    let mut sha_url: Option<String> = None;
    let mut asset_size = 0u64;
    let mut digest_sha = String::new();
    let mut names: Vec<String> = Vec::new();
    for a in assets {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let url = a.get("browser_download_url").and_then(|u| u.as_str()).unwrap_or("");
        if !name.is_empty() {
            names.push(name.to_string());
        }
        if kind.matches(name) && asset_url.is_none() {
            validate_asset_url(url)?;
            asset_url = Some(url.to_string());
            asset_name = name.to_string();
            asset_size = a.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            // GitHub's own asset digest is a fallback when the notes have no hash line.
            if let Some(d) = a.get("digest").and_then(|d| d.as_str()) {
                if let Some(hex) = d.strip_prefix("sha256:") {
                    let hex = hex.trim().to_ascii_lowercase();
                    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        digest_sha = hex;
                    }
                }
            }
        } else if kind.sha_matches(name) && sha_url.is_none() {
            validate_asset_url(url)?;
            sha_url = Some(url.to_string());
        }
    }
    let Some(asset_url) = asset_url else {
        return Err(match kind {
            AssetKind::Exe => format!("Release {tag} has no {ASSET_EXE} asset."),
            AssetKind::AppImage => format!(
                "Release {tag} has no Linux AppImage asset ({}); that release cannot be installed on Linux. Assets in the release: {}.",
                kind.label(),
                if names.is_empty() { "none".to_string() } else { names.join(", ") }
            ),
        });
    };
    // The SHA-256 line at the bottom of the release notes is the normal checksum source; the
    // GitHub asset digest and a legacy `.sha256` asset are fallbacks.
    let mut expected_sha = parse_sha_from_notes(&asset_name, full_body).unwrap_or_default();
    if expected_sha.is_empty() {
        expected_sha = digest_sha;
    }
    if expected_sha.is_empty() && sha_url.is_none() {
        return Err(format!(
            "Release {tag} has no SHA-256 checksum for {asset_name} in its release notes or as a .sha256 asset; unsigned update refused."
        ));
    }
    if asset_size == 0 || asset_size > 400 * 1024 * 1024 {
        return Err(format!("Release {tag} asset size is not plausible ({asset_size} bytes)."));
    }
    Ok(ReleaseInfo { tag, asset_url, sha_url, expected_sha, asset_name, asset_size, notes })
}

/// Platform release parse: synapsis.exe on Windows, synapsis-*-x86_64.AppImage on Linux.
pub fn parse_release_json(body: &str) -> Result<ReleaseInfo, String> {
    parse_release_json_for(AssetKind::for_this_os(), body)
}

pub fn fetch_latest() -> Result<ReleaseInfo, String> {
    let body = http_get(RELEASE_API_URL).map_err(|e| format!("Could not check GitHub releases: {e}"))?;
    let text = String::from_utf8(body).map_err(|_| "Release response is not UTF-8.".to_string())?;
    parse_release_json(&text)
}

/// Expected SHA-256 for the downloaded release file: the release notes hash (or GitHub asset
/// digest) when the release has one, else the legacy `.sha256` asset from the same release.
fn expected_sha(rel: &ReleaseInfo) -> Result<String, String> {
    let h = rel.expected_sha.trim().to_ascii_lowercase();
    if h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(h);
    }
    let Some(url) = rel.sha_url.as_deref() else {
        return Err(format!(
            "Release {} has no SHA-256 checksum for {} in its release notes or as a .sha256 asset; unsigned update refused.",
            rel.tag, rel.asset_name
        ));
    };
    validate_asset_url(url)?;
    let sha_body = http_get(url).map_err(|e| format!("Checksum download failed: {e}"))?;
    let sha_text = String::from_utf8(sha_body).map_err(|_| "Checksum file is not UTF-8.".to_string())?;
    parse_sha_file(&sha_text).ok_or_else(|| "Checksum file has no valid SHA-256 value.".to_string())
}

// ---------------------------------------------------------------------------
// Windows install (exe swap with a waiting cmd helper)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn install_downloaded(rel: &ReleaseInfo) -> Result<(String, bool), String> {
    validate_asset_url(&rel.asset_url)?;
    let exe = http_get(&rel.asset_url).map_err(|e| format!("Update download failed: {e}"))?;
    if exe.len() < 1024 * 100 || exe.len() as u64 > 300 * 1024 * 1024 {
        return Err(format!("Downloaded exe size is not plausible ({} bytes).", exe.len()));
    }
    if &exe[..2] != b"MZ" {
        return Err("Downloaded file is not a Windows executable (missing MZ header).".into());
    }
    let expected = expected_sha(rel)?;
    let actual = sha256_hex(&exe);
    if actual != expected {
        return Err(format!("SHA-256 mismatch: release says {expected}, downloaded file is {actual}. Update refused."));
    }
    let cur_exe = std::env::current_exe().map_err(|e| format!("Cannot find current exe path: {e}"))?;
    let safe_tag: String = rel.tag.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
    let dir = std::env::temp_dir().join(format!("synapsis-update-{safe_tag}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create update folder: {e}"))?;
    let new_exe = dir.join(ASSET_EXE);
    std::fs::write(&new_exe, &exe).map_err(|e| format!("Cannot write update file: {e}"))?;
    // Re-read the written file and verify the hash again before the helper touches the install.
    let check = std::fs::read(&new_exe).map_err(|e| format!("Cannot re-read update file: {e}"))?;
    if sha256_hex(&check) != expected {
        return Err("Written update file failed the second SHA-256 check. Update refused.".into());
    }
    start_restart_helper(&cur_exe, &new_exe, &dir, std::process::id())?;
    Ok((
        format!(
            "Update {} downloaded from the {REPO_OWNER}/{REPO_NAME} release, SHA-256 verified ({expected}), and ready. Synapsis will restart to finish the update.",
            rel.tag
        ),
        true,
    ))
}

#[cfg(windows)]
fn start_restart_helper(cur_exe: &std::path::Path, new_exe: &std::path::Path, dir: &std::path::Path, pid: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let script = dir.join("apply-update.cmd");
    let q = |p: &std::path::Path| p.display().to_string().replace('%', "%%");
    // Use absolute Windows tools for the PID wait. A PATH entry with Git usr/bin puts GNU find
    // before find.exe, which broke the wait loop and made the copy race the running app.
    let tasklist = "%SystemRoot%\\System32\\tasklist.exe";
    let find = "%SystemRoot%\\System32\\find.exe";
    let ping = "%SystemRoot%\\System32\\ping.exe";
    let body = format!(
        "@echo off\r\n:wait\r\n\"{tasklist}\" /FI \"PID eq {pid}\" /NH 2>nul | \"{find}\" \"{pid}\" >nul\r\nif not errorlevel 1 (\r\n  \"{ping}\" -n 2 127.0.0.1 >nul\r\n  goto wait\r\n)\r\ncopy /Y \"{}\" \"{}\" >nul\r\nif errorlevel 1 exit /b 1\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
        q(new_exe),
        q(cur_exe),
        q(cur_exe)
    );
    std::fs::write(&script, body).map_err(|e| format!("Cannot write update helper script: {e}"))?;
    std::process::Command::new("cmd.exe")
        .args(["/C", &script.display().to_string()])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn()
        .map_err(|e| format!("Cannot start update helper: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Linux install (AppImage swap with a backup and a waiting sh helper)
// ---------------------------------------------------------------------------

/// Path of the AppImage this process runs from: the `APPIMAGE` environment variable set by
/// the AppImage runtime. A development build run directly from `target/release/synapsis` has
/// no `APPIMAGE`, so there is nothing to replace.
pub fn appimage_target() -> Result<std::path::PathBuf, String> {
    let manual = format!("Download the new AppImage from {RELEASES_PAGE} and run it.");
    match std::env::var("APPIMAGE") {
        Ok(raw) if !raw.trim().is_empty() => {
            let p = std::path::PathBuf::from(raw.trim());
            if !p.is_file() {
                return Err(format!("APPIMAGE is set to {}, but that file does not exist. {manual}", p.display()));
            }
            Ok(p.canonicalize().unwrap_or(p))
        }
        _ => Err(format!(
            "Synapsis is not running from an AppImage (APPIMAGE is not set), so it cannot replace itself. {manual}"
        )),
    }
}

#[cfg(target_os = "linux")]
fn install_downloaded(rel: &ReleaseInfo) -> Result<(String, bool), String> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;

    validate_asset_url(&rel.asset_url)?;
    let target = appimage_target()?;
    let Some(dir) = target.parent().map(|p| p.to_path_buf()) else {
        return Err(format!("Cannot find the folder of the AppImage {}.", target.display()));
    };
    let file_name = target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "synapsis.AppImage".into());
    let safe_tag: String = rel.tag.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
    let tmp = dir.join(format!(".{file_name}.update-{safe_tag}-{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    linux_http::download(&rel.asset_url, &tmp, &mut |_, _| true).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Update download failed: {e}. The installed AppImage was not changed. If Synapsis cannot write to the AppImage folder, download the new AppImage from {RELEASES_PAGE} and replace the file by hand.")
    })?;
    let cleanup_tmp = |tmp: &std::path::Path| {
        let _ = std::fs::remove_file(tmp);
    };
    let meta = match std::fs::metadata(&tmp) {
        Ok(m) => m,
        Err(e) => {
            cleanup_tmp(&tmp);
            return Err(format!("Cannot read the downloaded AppImage: {e}. The installed AppImage was not changed."));
        }
    };
    if meta.len() < 1024 * 1024 || meta.len() > 400 * 1024 * 1024 {
        cleanup_tmp(&tmp);
        return Err(format!("Downloaded AppImage size is not plausible ({} bytes). Update refused.", meta.len()));
    }
    let bytes = match std::fs::read(&tmp) {
        Ok(b) => b,
        Err(e) => {
            cleanup_tmp(&tmp);
            return Err(format!("Cannot read the downloaded AppImage: {e}. The installed AppImage was not changed."));
        }
    };
    if !bytes.starts_with(b"\x7fELF") {
        cleanup_tmp(&tmp);
        return Err("Downloaded file is not a Linux AppImage (missing ELF header). Update refused.".into());
    }
    let expected = match expected_sha(rel) {
        Ok(h) => h,
        Err(e) => {
            cleanup_tmp(&tmp);
            let e = e.trim_end_matches('.').to_string();
            return Err(format!("{e}. The installed AppImage was not changed."));
        }
    };
    let actual = sha256_hex(&bytes);
    if actual != expected {
        cleanup_tmp(&tmp);
        return Err(format!(
            "SHA-256 mismatch: release says {expected}, downloaded file is {actual}. Update refused. The installed AppImage was not changed."
        ));
    }
    if let Err(e) = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)) {
        cleanup_tmp(&tmp);
        return Err(format!("Cannot set the executable bit on the downloaded AppImage: {e}. The installed AppImage was not changed."));
    }
    if let Ok(f) = std::fs::File::open(&tmp) {
        let _ = f.sync_all();
    }
    drop(bytes);
    // Keep the old file as a backup until the swap is verified.
    let backup = dir.join(format!("{file_name}.old"));
    let _ = std::fs::remove_file(&backup);
    if let Err(e) = std::fs::rename(&target, &backup) {
        cleanup_tmp(&tmp);
        let hint = if e.kind() == std::io::ErrorKind::PermissionDenied {
            format!("Permission denied writing to {}. Move the AppImage to a folder your user can write to and try again, or", dir.display())
        } else {
            "Cannot move the current AppImage aside.".to_string()
        };
        return Err(format!(
            "{hint} replace it by hand: download {} from {RELEASES_PAGE} and run it. Error: {e}. The installed AppImage was not changed.",
            rel.asset_name
        ));
    }
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::rename(&backup, &target);
        cleanup_tmp(&tmp);
        return Err(format!(
            "Cannot move the new AppImage into place at {}: {e}. The previous AppImage was restored. Download {} from {RELEASES_PAGE} and replace the file by hand.",
            target.display(),
            rel.asset_name
        ));
    }
    // Check the written file again before the backup is released to the restart helper.
    let check = match std::fs::read(&target) {
        Ok(b) => sha256_hex(&b),
        Err(e) => {
            let _ = std::fs::remove_file(&target);
            let _ = std::fs::rename(&backup, &target);
            return Err(format!("Cannot re-read the new AppImage: {e}. The previous AppImage was restored."));
        }
    };
    if check != expected {
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::rename(&backup, &target);
        return Err("Written AppImage failed the second SHA-256 check. The previous AppImage was restored.".into());
    }
    let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    let mode_note = std::fs::metadata(&target)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false);
    if !mode_note {
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    let extracted_run = std::env::var("APPIMAGE_EXTRACT_AND_RUN").ok().map(|v| !v.is_empty() && v != "0").unwrap_or(false);
    let run_note = if extracted_run {
        " (APPIMAGE_EXTRACT_AND_RUN was set; the file on disk was replaced and the new version starts as a normal AppImage)"
    } else {
        ""
    };
    // Helper: wait for this process to exit, remove the backup, start the new AppImage.
    let script = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; rm -f -- \"$2\"; exec \"$3\"";
    let spawn = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg("synapsis-update")
        .arg(std::process::id().to_string())
        .arg(&backup)
        .arg(&target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn();
    match spawn {
        Ok(_) => Ok((
            format!(
                "Update {} downloaded from the {REPO_OWNER}/{REPO_NAME} release, SHA-256 verified ({expected}), and {} was replaced (executable bit kept){run_note}. Synapsis will close and start the new version; the old file is removed after the swap.",
                rel.tag,
                target.display()
            ),
            true,
        )),
        Err(e) => Ok((
            format!(
                "Update {} downloaded, SHA-256 verified ({expected}), and {} was replaced (executable bit kept){run_note}. The automatic restart did not start ({e}); start Synapsis again from the AppImage to use the new version. The previous file is kept at {}.",
                rel.tag,
                target.display(),
                backup.display()
            ),
            false,
        )),
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn install_downloaded(_rel: &ReleaseInfo) -> Result<(String, bool), String> {
    Err("Updates are supported on Windows and Linux only.".into())
}

/// Result of an update attempt. `restart` is true when a helper is waiting to start the new
/// version after this process exits.
pub fn perform_update() -> Result<(String, bool), String> {
    let rel = fetch_latest()?;
    if !is_newer(&rel.tag, APP_VERSION) {
        return Ok((format!("Synapsis is up to date (v{APP_VERSION}; latest release is {}).", rel.tag), false));
    }
    install_downloaded(&rel)
}

/// CLI `--update-install`: same download, SHA-256 verification and swap as Settings >
/// Check For Updates.
pub fn cli_install() -> Result<String, String> {
    let (msg, restart) = perform_update()?;
    if restart {
        Ok(format!("{msg} Restarting: this process closes and the new version starts."))
    } else {
        Ok(msg)
    }
}

/// CLI `--update-check`: check only, never download or install.
pub fn cli_check() -> Result<String, String> {
    let rel = fetch_latest()?;
    if is_newer(&rel.tag, APP_VERSION) {
        Ok(format!(
            "Update available: {} ({} asset {}, {} bytes). Installed: v{APP_VERSION}. Run Synapsis and use Settings > Check For Updates to install.",
            rel.tag, REPO_OWNER, rel.asset_name, rel.asset_size
        ))
    } else {
        Ok(format!("Synapsis is up to date: installed v{APP_VERSION}, latest release {}.", rel.tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn version_compare_handles_v_prefix() {
        assert!(is_newer("v0.3.0", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(parse_version("v1.2.3-beta").is_some());
        assert!(parse_version("not-a-version").is_none());
    }

    #[test]
    fn asset_url_must_be_from_synapsis_release() {
        assert!(validate_asset_url("https://github.com/fyzenon/synapsis/releases/download/v0.2.0/synapsis.exe").is_ok());
        assert!(validate_asset_url("https://github.com/evil/synapsis/releases/download/v0.2.0/synapsis.exe").is_err());
        assert!(validate_asset_url("http://github.com/fyzenon/synapsis/releases/download/v0.2.0/synapsis.exe").is_err());
        assert!(validate_asset_url("https://example.com/synapsis.exe").is_err());
    }

    #[test]
    fn release_json_requires_exe_and_checksum() {
        let ok = r#"{"tag_name":"v0.3.0","body":"notes","assets":[
            {"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v0.3.0/synapsis.exe","size":1234567},
            {"name":"synapsis.exe.sha256","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v0.3.0/synapsis.exe.sha256","size":80}]}"#;
        let rel = parse_release_json_for(AssetKind::Exe, ok).unwrap();
        assert_eq!(rel.tag, "v0.3.0");
        assert_eq!(rel.asset_name, "synapsis.exe");
        assert_eq!(rel.sha_url.as_deref(), Some("https://github.com/fyzenon/synapsis/releases/download/v0.3.0/synapsis.exe.sha256"));
        let no_sha = r#"{"tag_name":"v0.3.0","assets":[
            {"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v0.3.0/synapsis.exe","size":1234567}]}"#;
        let err = parse_release_json_for(AssetKind::Exe, no_sha).unwrap_err();
        assert!(err.contains("checksum") && err.contains("release notes"), "unexpected error: {err}");
    }

    #[test]
    fn linux_release_json_needs_an_appimage_asset() {
        let appimage = r#"{"tag_name":"v1.0.1","body":"notes","assets":[
            {"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe","size":14382080},
            {"name":"synapsis.exe.sha256","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe.sha256","size":80},
            {"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage","size":6000000},
            {"name":"synapsis-1.0.1-x86_64.AppImage.sha256","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage.sha256","size":90}]}"#;
        let rel = parse_release_json_for(AssetKind::AppImage, appimage).unwrap();
        assert_eq!(rel.asset_name, "synapsis-1.0.1-x86_64.AppImage");
        assert!(rel.asset_url.ends_with("/synapsis-1.0.1-x86_64.AppImage"));
        assert_eq!(rel.sha_url.as_deref(), Some("https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage.sha256"));
        // The Windows asset alone is not enough for Linux.
        let exe_only = r#"{"tag_name":"v1.0.1","assets":[
            {"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe","size":14382080},
            {"name":"synapsis.exe.sha256","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe.sha256","size":80}]}"#;
        let err = parse_release_json_for(AssetKind::AppImage, exe_only).unwrap_err();
        assert!(err.contains("no Linux AppImage asset"), "unexpected error: {err}");
        // A Windows build never picks an AppImage and a Linux build never picks the exe.
        assert!(parse_release_json_for(AssetKind::Exe, appimage).unwrap().asset_name == "synapsis.exe");
        // A missing AppImage checksum is refused.
        let no_sha = r#"{"tag_name":"v1.0.1","assets":[
            {"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage","size":6000000}]}"#;
        let err = parse_release_json_for(AssetKind::AppImage, no_sha).unwrap_err();
        assert!(err.contains("checksum") && err.contains("release notes"), "unexpected error: {err}");
    }

    #[test]
    fn release_notes_hash_is_enough_without_sha_asset() {
        let h_exe = "a".repeat(64);
        let h_app = "b".repeat(64);
        let json = format!(
            r#"{{"tag_name":"v1.0.1","body":"Synapsis v1.0.1.\n\n- change\n\n`synapsis.exe` SHA-256: `{h_exe}` (14382080 bytes)\n`synapsis-1.0.1-x86_64.AppImage` SHA-256: `{h_app}` (6497472 bytes)","assets":[
            {{"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe","size":14382080}},
            {{"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage","size":6497472}}]}}"#
        );
        let exe = parse_release_json_for(AssetKind::Exe, &json).unwrap();
        assert_eq!(exe.expected_sha, h_exe);
        assert!(exe.sha_url.is_none());
        assert_eq!(exe.asset_size, 14382080);
        let app = parse_release_json_for(AssetKind::AppImage, &json).unwrap();
        assert_eq!(app.expected_sha, h_app);
        assert!(app.sha_url.is_none());
        assert_eq!(app.asset_size, 6497472);
    }

    #[test]
    fn sha_from_notes_matches_only_the_exact_asset_line() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let notes = format!(
            "Release notes\n\n`synapsis.exe.sha256` is mentioned here with synapsis.exe but has no hash.\n`synapsis.exe` SHA-256: `{a}` (14,382,080 bytes)\n`synapsis-1.0.1-x86_64.AppImage` sha256: {b} (6,497,472 bytes)\n"
        );
        assert_eq!(parse_sha_from_notes("synapsis.exe", &notes), Some(a.clone()));
        assert_eq!(parse_sha_from_notes("synapsis-1.0.1-x86_64.AppImage", &notes), Some(b.clone()));
        assert_eq!(parse_sha_from_notes("synapsis-1.0.0-x86_64.AppImage", &notes), None);
        assert_eq!(parse_sha_from_notes("synapsis.exe", "no hashes here"), None);
        assert_eq!(parse_sha_from_notes("synapsis.exe", "`synapsis.exe` SHA-256: `abc`"), None);
    }

    #[test]
    fn asset_digest_is_a_fallback_when_notes_have_no_hash() {
        let h = "c".repeat(64);
        let json = format!(
            r#"{{"tag_name":"v1.0.1","body":"notes only","assets":[{{"name":"synapsis.exe","browser_download_url":"https://github.com/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe","size":14382080,"digest":"sha256:{h}"}}]}}"#
        );
        let rel = parse_release_json_for(AssetKind::Exe, &json).unwrap();
        assert_eq!(rel.expected_sha, h);
        assert!(rel.sha_url.is_none());
    }

    #[test]
    fn checksum_file_parser_reads_first_64_hex_digits() {
        let h = "a".repeat(64);
        assert_eq!(parse_sha_file(&format!("{h}  synapsis.exe\n")), Some(h.clone()));
        assert_eq!(parse_sha_file("nope"), None);
    }
}
