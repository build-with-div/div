//! The bundled fonts match the assets manifest the reference pages use, and
//! Div registers each with the reference pages' `@font-face` descriptor.

use div::prelude::*;
use div::{FontAxisRange, FontStyleRange};
use div_components::fonts::{register_fonts, BUNDLED_FONTS};
use std::path::Path;

const MANIFEST: &str = include_str!("../../../tests/fidelity/components/assets/manifest.json");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn bundled_fonts_are_the_manifest_faces() {
    let manifest: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    let faces = manifest["font_faces"].as_array().unwrap();
    assert_eq!(faces.len(), BUNDLED_FONTS.len());
    for (face, font) in faces.iter().zip(BUNDLED_FONTS) {
        assert_eq!(face["family"], font.family);
        assert_eq!(face["file"], font.file);
        assert_eq!(face["style"], "normal");
        let weight = face["weight"].as_array().unwrap();
        let descriptor = font.descriptor();
        assert_eq!(descriptor.style, FontStyleRange::Normal);
        assert_eq!(
            descriptor.weight,
            FontAxisRange::new(
                weight[0].as_f64().unwrap() as f32,
                weight[1].as_f64().unwrap() as f32
            ),
            "{}",
            font.family
        );
    }
}

/// The crate carries the licences of what it bundles, so that they go where
/// it goes: `div build` copies them from here.
#[test]
fn the_licences_in_the_crate_are_the_originals() {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR"));
    let originals = ours.join("../../tests/fidelity/components");
    for (copy, original) in [
        ("assets/fonts/geist/OFL.txt", "assets/fonts/geist/OFL.txt"),
        ("assets/fonts/inter/OFL.txt", "assets/fonts/inter/OFL.txt"),
        ("assets/icons/lucide/LICENSE", "assets/icons/lucide/LICENSE"),
        (
            "licences/LICENSE-shadcn-ui.md",
            "reference/shadcn/LICENSE.md",
        ),
    ] {
        assert_eq!(
            std::fs::read(ours.join(copy)).unwrap(),
            std::fs::read(originals.join(original)).unwrap(),
            "{copy}"
        );
    }
}

#[test]
fn registered_fonts_are_the_manifest_files() {
    let manifest: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    let files = manifest["files"].as_array().unwrap();
    let app = HeadlessApp::with_options(
        ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap(),
        EngineOptions::default(),
    )
    .unwrap();
    let handles = register_fonts(app.document()).unwrap();
    assert_eq!(handles.len(), BUNDLED_FONTS.len());
    for (handle, font) in handles.into_iter().zip(BUNDLED_FONTS) {
        let info = app.document().font_face_info(handle).unwrap();
        let entry = files
            .iter()
            .find(|entry| entry["file"] == font.file)
            .unwrap_or_else(|| panic!("{} is not in the manifest", font.file));
        assert_eq!(entry["sha256"], hex(&info.sha256), "{}", font.file);
        assert_eq!(info.byte_length, font.bytes.len());
        assert_eq!(info.descriptor.family, font.family);
    }
}
