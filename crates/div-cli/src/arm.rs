//! Tools needed for native Windows and Linux ARM64 builds.

pub const WINDOWS: &str = "Windows ARM64 (aarch64-pc-windows-msvc, MSVC ARM64 and LLVM for ARM64)";
pub const LINUX: &str = "Linux ARM64 (aarch64-unknown-linux-gnu, clang and clang++)";

pub fn msvc(arch: &str) -> (&'static str, &'static str) {
    if arch == "aarch64" {
        (
            "Microsoft.VisualStudio.Component.VC.Tools.ARM64",
            "install Desktop development with C++ including the MSVC ARM64 build tools and Windows SDK for aarch64-pc-windows-msvc",
        )
    } else {
        (
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "install the Visual Studio C++ build tools (Desktop development with C++)",
        )
    }
}

pub fn rust(os: &str, arch: &str) -> &'static str {
    match (os, arch) {
        ("windows", "aarch64") => "install Rust from https://rustup.rs and run rustup default stable-aarch64-pc-windows-msvc",
        ("linux", "aarch64") => "install Rust from https://rustup.rs and run rustup default stable-aarch64-unknown-linux-gnu",
        _ => "install Rust from https://rustup.rs",
    }
}

#[test]
fn native_tools_are_in_the_guide() {
    let guide = include_str!("../../../site/src/content/docs/docs/getting-started.md");
    for (os, triple) in [
        ("windows", "aarch64-pc-windows-msvc"),
        ("linux", "aarch64-unknown-linux-gnu"),
    ] {
        let command = format!("rustup default stable-{triple}");
        assert!(rust(os, "aarch64").contains(&command));
        assert!(guide.contains(&command));
    }
    assert!(msvc("aarch64").0.ends_with(".ARM64"));
    assert!(msvc("x86_64").0.ends_with(".x86.x64"));
}
