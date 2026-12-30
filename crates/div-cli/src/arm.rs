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

/// Windows on ARM can run x64 clang.exe. An ARM64 Rust build script still
/// needs an ARM64 copy of libclang.dll in its own process.
/// Check the PE Machine field without loading the library.
pub fn dll_arch(mut file: impl std::io::Read + std::io::Seek) -> Option<&'static str> {
    let mut dos = [0; 64];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(dos[0x3c..].try_into().ok()?);
    file.seek(std::io::SeekFrom::Start(offset.into())).ok()?;
    let mut pe = [0; 6];
    file.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    match u16::from_le_bytes([pe[4], pe[5]]) {
        0x8664 => Some("x86_64"),
        0xaa64 => Some("aarch64"),
        _ => None,
    }
}

#[test]
fn windows_llvm_dll_uses_the_machine_in_the_pe_header() {
    use std::io::Cursor;

    let mut dll = [0; 518];
    dll[..2].copy_from_slice(b"MZ");
    dll[0x3c..0x40].copy_from_slice(&512u32.to_le_bytes());
    dll[512..516].copy_from_slice(b"PE\0\0");
    for (machine, arch) in [(0x8664u16, "x86_64"), (0xaa64, "aarch64")] {
        dll[516..].copy_from_slice(&machine.to_le_bytes());
        assert_eq!(dll_arch(Cursor::new(dll)), Some(arch));
    }
    assert_eq!(dll_arch(Cursor::new(&dll[..517])), None);
    dll[512] = 0;
    assert_eq!(dll_arch(Cursor::new(dll)), None);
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
