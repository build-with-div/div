use std::path::PathBuf;

/// Rustup ships a driver-compatible LLD beside the host's Rust libraries.
/// Distribution toolchains can omit it and use their system LLD instead.
fn bundled_lld() -> Option<PathBuf> {
    let output = std::process::Command::new(std::env::var_os("RUSTC")?)
        .args(["--print", "target-libdir"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let libdir = std::str::from_utf8(&output.stdout).ok()?.trim_end();
    let bin = std::path::Path::new(libdir).parent()?.join("bin/gcc-ld");
    bin.join("ld.lld").is_file().then_some(bin)
}

fn main() {
    let map = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"))
        .join("divui.map");
    println!("cargo:rerun-if-changed={}", map.display());
    if std::env::var_os("CARGO_CFG_TARGET_OS").as_deref() == Some(std::ffi::OsStr::new("linux")) {
        // GNU ld rejects rustc's anonymous export map alongside DIVUI_0.2.
        // The SDK builds both architectures with Rust 1.87, which can select
        // GNU ld on either. Use LLD for the shared library alone.
        if matches!(
            std::env::var("TARGET").as_deref(),
            Ok("aarch64-unknown-linux-gnu" | "x86_64-unknown-linux-gnu")
        ) {
            if let Some(bin) = bundled_lld() {
                println!("cargo:rustc-cdylib-link-arg=-B{}", bin.display());
            }
            println!("cargo:rustc-cdylib-link-arg=-fuse-ld=lld");
        }
        println!(
            "cargo:rustc-cdylib-link-arg=-Wl,--version-script={}",
            map.display()
        );
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libdivui.so.0");
    }
    // Without a name of its own a program would look for the library in the
    // folder it was built in.
    if std::env::var_os("CARGO_CFG_TARGET_OS").as_deref() == Some(std::ffi::OsStr::new("macos")) {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/libdivui.0.dylib");
    }
}
