//! Single-instance guard for the desktop UI.
//!
//! A normal GUI launch takes a per-session lock: a named mutex (`Local\Synapsis.SingleInstance`)
//! on Windows and an abstract Unix socket lock on Linux. If another Synapsis already owns it,
//! this process never creates a window, a tray icon or a HID session: it asks the running
//! instance to open its window (the same "Open" notification the tray icon sends, so the
//! running UI thread shows/restores the window itself) and exits. If the running instance is on
//! its way out (tray Exit, update restart) when the second launch arrives, the lock is released
//! while this process waits: it then takes the lock itself and starts normally, so a launch
//! during an exit never leaves zero Synapsis apps running.
//! CLI flags (`--self-check`, `--version`, `--scan`, `--update-install`, ...) return before this
//! guard runs, so they always work while the GUI is open.
//!
//! There is no environment override: every GUI launch, including --startup and test launches,
//! uses the one shared lock, so two Synapsis apps can never run at the same time.

/// Result of the single-instance check for a GUI launch.
pub enum Launch {
    /// This process owns the single-instance lock and may open the window.
    Primary,
    /// Another Synapsis owns the lock and keeps running. `asked` is true when it received the
    /// Open request (its tray window took the message).
    Existing { asked: bool },
}

#[cfg(windows)]
mod imp {
    use super::Launch;
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    /// Keeps the first instance's mutex handle open for the whole process lifetime.
    static MUTEX: OnceLock<usize> = OnceLock::new();

    fn open_mutex(name: &[u16]) -> (*mut core::ffi::c_void, bool) {
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return (handle, false);
        }
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        (handle, already_exists)
    }

    /// Decide whether this process may open the GUI window. When another instance owns the
    /// mutex, ask it to open its window and return `Existing`; when it exits while we wait,
    /// take the mutex and return `Primary`.
    pub fn acquire() -> Launch {
        let name: Vec<u16> = "Local\\Synapsis.SingleInstance".encode_utf16().chain(std::iter::once(0)).collect();
        let mut asked = false;
        for _ in 0..100 {
            let (handle, already_exists) = open_mutex(&name);
            if handle.is_null() {
                // Could not create the mutex: fail open so the app can still start.
                return Launch::Primary;
            }
            if !already_exists {
                let _ = MUTEX.set(handle as usize);
                return Launch::Primary;
            }
            unsafe { CloseHandle(handle) };
            if synapsis::tray::signal_existing_open() {
                asked = true;
                // The running instance owns the tray window and received the Open request.
                // Make sure it is still running after a moment: if it was on its way out (tray
                // Exit or an update restart), the next pass takes the mutex instead.
                std::thread::sleep(Duration::from_millis(250));
                let (probe, still_there) = open_mutex(&name);
                if probe.is_null() {
                    return Launch::Existing { asked };
                }
                unsafe { CloseHandle(probe) };
                if still_there {
                    return Launch::Existing { asked };
                }
            } else {
                // The running instance may still be creating its tray window; retry.
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        Launch::Existing { asked }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Launch;
    use std::os::fd::RawFd;
    use std::time::Duration;

    /// Keeps the first instance's lock socket open for the whole process lifetime.
    static LOCK_FD: std::sync::OnceLock<RawFd> = std::sync::OnceLock::new();

    fn lock_name() -> String {
        let uid = unsafe { libc::getuid() };
        format!("\0synapsis-single-instance-{uid}")
    }

    // sockaddr_un: sa_family (2 bytes) + path; abstract names start with a NUL byte.
    #[repr(C)]
    struct SockAddrUn {
        family: u16,
        path: [u8; 108],
    }

    fn abstract_addr(name: &str) -> (SockAddrUn, libc::socklen_t) {
        let mut addr = SockAddrUn { family: libc::AF_UNIX as u16, path: [0u8; 108] };
        let bytes = name.as_bytes();
        let n = bytes.len().min(107);
        addr.path[..n].copy_from_slice(&bytes[..n]);
        (addr, (2 + n) as libc::socklen_t)
    }

    /// Try to bind the abstract lock socket. Ok(fd) means this process owns the lock;
    /// Err(EADDRINUSE) means another Synapsis owns it.
    fn try_bind(name: &str) -> Result<RawFd, i32> {
        let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO));
        }
        let (addr, len) = abstract_addr(name);
        let r = unsafe { libc::bind(fd, &addr as *const _ as *const libc::sockaddr, len) };
        if r < 0 {
            let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
            unsafe { libc::close(fd) };
            return Err(e);
        }
        Ok(fd)
    }

    /// Tell the running instance to show its window by connecting to its lock socket. This
    /// works without D-Bus or a StatusNotifier tray host. Returns false when no listener is
    /// ready yet (the owner is starting or exiting).
    fn ask_running_instance(name: &str) -> bool {
        let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return false;
        }
        let (addr, len) = abstract_addr(name);
        let r = unsafe { libc::connect(fd, &addr as *const _ as *const libc::sockaddr, len) };
        let asked = if r == 0 {
            let msg = b"open";
            unsafe { libc::write(fd, msg.as_ptr() as *const libc::c_void, msg.len()) > 0 }
        } else {
            false
        };
        unsafe { libc::close(fd) };
        asked
    }

    /// Take ownership of the lock socket and listen on it: every later launch connects and
    /// this thread asks the UI thread to show and focus its window (with or without a
    /// StatusNotifier tray host).
    fn own_lock(fd: RawFd) -> Launch {
        let _ = LOCK_FD.set(fd);
        unsafe { libc::listen(fd, 8) };
        let _ = std::thread::Builder::new()
            .name("synapsis-open-listener".into())
            .spawn(move || loop {
                let conn = unsafe { libc::accept(fd, std::ptr::null_mut(), std::ptr::null_mut()) };
                if conn < 0 {
                    let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
                    if e == libc::EINTR {
                        continue;
                    }
                    break;
                }
                let mut buf = [0u8; 16];
                let _ = unsafe { libc::read(conn, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                unsafe { libc::close(conn) };
                synapsis::tray::request_open();
            });
        Launch::Primary
    }

    /// Decide whether this process may open the GUI window. The lock is an abstract Unix
    /// socket: the kernel releases it as soon as the owning process exits, so a launch during
    /// an exit takes over cleanly. The same socket carries the open request, so a second
    /// launch raises the window even when no StatusNotifier tray host exists.
    pub fn acquire() -> Launch {
        let name = lock_name();
        let mut asked = false;
        for _ in 0..100 {
            match try_bind(&name) {
                Ok(fd) => return own_lock(fd),
                Err(libc::EADDRINUSE) => {
                    if ask_running_instance(&name) {
                        asked = true;
                        std::thread::sleep(Duration::from_millis(250));
                        // If the owner exited, the next bind succeeds and we start normally.
                        if let Ok(fd) = try_bind(&name) {
                            return own_lock(fd);
                        }
                        return Launch::Existing { asked };
                    }
                    // The owner is still starting its listener (or is exiting): wait and retry.
                    std::thread::sleep(Duration::from_millis(60));
                }
                Err(_) => return Launch::Primary,
            }
        }
        Launch::Existing { asked }
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
mod imp {
    use super::Launch;

    pub fn acquire() -> Launch {
        Launch::Primary
    }
}

pub use imp::acquire;
