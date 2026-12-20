fn main() {
    // Provide libshlwapi.a generated with rust-lld for GNU builds without dlltool.
    #[cfg(all(windows, target_env = "gnu"))]
    {
        println!("cargo:rustc-link-search=native=vendor/lib");
        // windows-link shim emits plain extern blocks; link the DLL import
        // libraries that its users (parking_lot_core, libloading, arboard) need.
        for lib in [
            "kernel32", "user32", "shell32", "ole32", "oleaut32", "gdi32", "ntdll", "advapi32",
        ] {
            println!("cargo:rustc-link-lib=dylib={lib}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/lib/libshlwapi.a");
}
