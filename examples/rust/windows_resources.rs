//! Link a Win32 .res file with the same icon group as `div build` and
//! a VERSIONINFO resource for Explorer. All resource records and version
//! children start on four-byte boundaries.

use crate::icon_images;
use std::{env, fs, path::PathBuf};

pub(crate) fn link() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../windows_resources.rs");
    println!("cargo:rerun-if-changed=../../../crates/div-cli/src/icon_images.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let manifest: toml::Table = toml::from_str(&fs::read_to_string("Cargo.toml")?)?;
    let metadata = &manifest["package"]["metadata"]["div"];
    let name = metadata["name"].as_str().ok_or("missing demo name")?;
    let icon = metadata["icon"].as_str().ok_or("missing demo icon")?;
    println!("cargo:rerun-if-changed={icon}");
    let images = icon_images::images(&fs::read(icon)?)?;
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]); // Win32 null header
    for (index, image) in images.iter().enumerate() {
        resource(&mut res, 3, u16::try_from(index + 1)?, &image.bytes);
    }
    resource(&mut res, 14, 1, &icon_images::group(&images));
    resource(&mut res, 16, 1, &version_info(name)?);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("demo.res");
    fs::write(&path, res)?;
    println!("cargo:rustc-link-arg-bins={}", path.display());
    Ok(())
}

fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}

fn resource(res: &mut Vec<u8>, kind: u16, id: u16, value: &[u8]) {
    res.extend((value.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for word in [0xffff, kind, 0xffff, id] {
        res.extend(word.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes());
    // Memory flags and language, then version and characteristics.
    let flags = if kind == 0 { 0u16 } else { 0x1030 };
    res.extend(flags.to_le_bytes());
    res.extend([0; 10]);
    res.extend(value);
    align(res);
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

// A version block records its own size in bytes. Its value length counts
// UTF-16 code units for strings and bytes for binary data.
fn block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 2];
    let length = if text { value.len() / 2 } else { value.len() };
    bytes.extend(u16::try_from(length).unwrap().to_le_bytes());
    bytes.extend(u16::from(text).to_le_bytes());
    bytes.extend(wide(key));
    align(&mut bytes);
    bytes.extend(value);
    for child in children {
        align(&mut bytes);
        bytes.extend(child);
    }
    let total = u16::try_from(bytes.len()).expect("version resource exceeds 65535 bytes");
    bytes[..2].copy_from_slice(&total.to_le_bytes());
    bytes
}

fn version_info(name: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let part = |key| env::var(key).unwrap().parse::<u16>().map(u32::from);
    let high = part("CARGO_PKG_VERSION_MAJOR")? << 16 | part("CARGO_PKG_VERSION_MINOR")?;
    let low = part("CARGO_PKG_VERSION_PATCH")? << 16;
    let prerelease = if env::var("CARGO_PKG_VERSION_PRE")?.is_empty() {
        0
    } else {
        2
    };
    // VS_FIXEDFILEINFO: signature, format, file and product versions,
    // valid flags, flags, NT/Win32, application, subtype and no timestamp.
    let fixed: Vec<_> = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, prerelease, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let version = env::var("CARGO_PKG_VERSION")?;
    let fields = [
        ("CompanyName", "Div contributors"),
        ("FileDescription", name),
        ("ProductName", name),
        ("FileVersion", version.as_str()),
        ("ProductVersion", version.as_str()),
    ]
    .map(|(key, value)| block(key, true, &wide(value), &[]));
    let strings = block("040904B0", true, &[], &fields);
    // English (United States), Unicode code page 1200.
    let translation = block("Translation", false, &[9, 4, 0xb0, 4], &[]);
    Ok(block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            block("StringFileInfo", true, &[], &[strings]),
            block("VarFileInfo", true, &[], &[translation]),
        ],
    ))
}
