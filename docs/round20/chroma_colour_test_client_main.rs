// Round 20 Chroma Test Client: a Works-with-Chroma style app that sends real Chroma Link
// colours through the installed Razer Chroma SDK (RzChromaSDK64.dll).
use std::ffi::c_void;
use std::time::{Duration, Instant};

#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}
const EMPTY: Guid = Guid { d1: 0, d2: 0, d3: 0, d4: [0; 8] };

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}

type InitFn = unsafe extern "system" fn() -> i32;
type UnInitFn = unsafe extern "system" fn() -> i32;
type CreateLinkFn = unsafe extern "system" fn(i32, *const u32, *mut Guid) -> i32;
type SetEffectFn = unsafe extern "system" fn(*const Guid) -> i32;
type DeleteEffectFn = unsafe extern "system" fn(*const Guid) -> i32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let dll_path = r"C:\Program Files\Razer Chroma SDK\bin\RzChromaSDK64.dll";
    let w = wide(dll_path);
    let dll = unsafe { LoadLibraryW(w.as_ptr()) };
    if dll.is_null() {
        println!("ERROR: cannot load {dll_path}");
        std::process::exit(1);
    }
    unsafe {
        let init: InitFn = std::mem::transmute(GetProcAddress(dll, b"Init\0".as_ptr()));
        let uninit: UnInitFn = std::mem::transmute(GetProcAddress(dll, b"UnInit\0".as_ptr()));
        let create: CreateLinkFn = std::mem::transmute(GetProcAddress(dll, b"CreateChromaLinkEffect\0".as_ptr()));
        let set: SetEffectFn = std::mem::transmute(GetProcAddress(dll, b"SetEffect\0".as_ptr()));
        let del: DeleteEffectFn = std::mem::transmute(GetProcAddress(dll, b"DeleteEffect\0".as_ptr()));
        let r = init();
        println!("Chroma Test Client: Init() = {r}");
        if r != 0 {
            std::process::exit(2);
        }
        // Colour steps: fixed multi-colour, red, green, blue, ring pattern (CL1..CL5), rainbow sweep.
        let steps: [(&str, [u32; 5]); 6] = [
            ("multi", [0x000000FF, 0x0000FF00, 0x00FF0000, 0x00FFFF00, 0x00FF00FF]),
            ("red", [0x000000FF; 5]),
            ("green", [0x0000FF00; 5]),
            ("blue", [0x00FF0000; 5]),
            ("ring", [0x000000FF, 0x0000FF00, 0x00FFFF00, 0x00FF8000, 0x00FF0000]),
            ("violet", [0x00FF00FF, 0x00C000FF, 0x008000FF, 0x00C000FF, 0x00FF00FF]),
        ];
        let start = Instant::now();
        let mut n = 0usize;
        let mut last_err = 0;
        while start.elapsed() < Duration::from_secs(secs) {
            let (name, cols) = &steps[n % steps.len()];
            let mut id = EMPTY;
            let cr = create(1 /* CHROMA_CUSTOM */, cols.as_ptr(), &mut id);
            let sr = if cr == 0 { set(&id) } else { -1 };
            if cr == 0 {
                del(&id);
            }
            println!(
                "Chroma Test Client -> SetEffect ChromaLink({name}) colours=[{:08X} {:08X} {:08X} {:08X} {:08X}] create={cr} set={sr} t={:.1}s",
                cols[0], cols[1], cols[2], cols[3], cols[4], start.elapsed().as_secs_f32()
            );
            use std::io::Write;
            let _ = std::io::stdout().flush();
            if sr != 0 {
                last_err = sr;
            }
            n += 1;
            std::thread::sleep(Duration::from_millis(700));
        }
        let ur = uninit();
        println!("Chroma Test Client: sent {n} colour steps, last SetEffect error = {last_err}, UnInit() = {ur}");
    }
}
