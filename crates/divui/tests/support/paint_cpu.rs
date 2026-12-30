//! The x86 reciprocal instruction has no ARM64 recording. Keep comparing
//! all pictures without a CPU-specific entry, including the other blends.

use serde_json::Value;
use std::collections::BTreeSet;

pub fn unrecorded(gaps: &Value) -> BTreeSet<&str> {
    gaps.as_array()
        .unwrap()
        .iter()
        .filter_map(|gap| gap["cpu"].as_object())
        .flat_map(|classes| classes.values())
        .flat_map(|pictures| pictures.as_object().unwrap().keys().map(String::as_str))
        .collect()
}

#[test]
fn only_the_two_recorded_blends_depend_on_rcpps() {
    let gaps = super::read(&std::path::Path::new(super::FIXTURE).join("div-gaps.json"));
    assert_eq!(
        unrecorded(&gaps),
        BTreeSet::from(["blend-color", "blend-color-burn"])
    );
}

/// Skia blend, filter and sampling differences from the x64 pictures.
/// Each pair is the exact changed pixel count and largest channel delta.
pub fn arm_samples(expected: &mut std::collections::BTreeMap<String, (u64, u64)>) {
    if !cfg!(target_arch = "aarch64") {
        return;
    }
    for (name, pixels, max) in [
        ("backdrop-blur-rounded", 1843, 1),
        ("background-blend", 1600, 1),
        ("blend-exclusion", 1976, 2),
        ("blend-hard-light", 1790, 1),
        ("blend-hue", 60, 1),
        ("blend-multiply", 1976, 1),
        ("blend-overlay", 1395, 1),
        ("blend-saturation", 2002, 1),
        ("filter-drop-shadow", 115, 1),
    ] {
        expected.insert(name.into(), (pixels, max));
    }
    if cfg!(windows) {
        expected.insert("radial-longer-hue".into(), (8, 1));
    } else if cfg!(target_os = "macos") {
        expected.insert("repeat-round".into(), (5730, 1));
    }
}
