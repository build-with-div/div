//! The x86 reciprocal instruction has no ARM64 counterpart. Compare all
//! the pictures on Windows and Linux using their measured ARM64 differences.

use serde_json::Value;
use std::collections::BTreeSet;

pub fn rcpps_blends(gaps: &Value) -> BTreeSet<&str> {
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
        rcpps_blends(&gaps),
        BTreeSet::from(["blend-color", "blend-color-burn"])
    );
}

/// These two gradients differ on short diagonals. In addition to the totals
/// below, check every changed (row, column, RGBA channel, Chrome, Div) tuple.
pub fn check_arm_blend(name: &str, chrome: &[u8], div: &[u8]) {
    if !cfg!(all(
        target_arch = "aarch64",
        any(windows, target_os = "linux")
    )) {
        return;
    }
    let mut expected: Vec<_> = match name {
        "blend-color" => (15..=31).map(|y| (y, y + 48, 2, 170, 171)).collect(),
        "blend-color-burn" => (16..=64)
            .step_by(2)
            .map(|y| (y, y + 15, 1, 28, 27))
            .chain(
                (42..=84)
                    .filter(|y| !matches!(y, 46 | 54 | 62 | 70 | 78))
                    .map(|y| (y, y - 22, 1, 28, 27)),
            )
            .collect(),
        _ => return,
    };
    expected.sort_unstable();
    assert_eq!(chrome.len(), div.len(), "{name}: byte count");
    let differences: Vec<_> = chrome
        .iter()
        .zip(div)
        .enumerate()
        .filter_map(|(i, (&a, &b))| {
            let pixel = i / 4;
            (a != b).then_some((pixel / super::WIDTH, pixel % super::WIDTH, i % 4, a, b))
        })
        .collect();
    assert_eq!(
        differences, expected,
        "{name}: ARM64 differences from Chrome"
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
    if cfg!(any(windows, target_os = "linux")) {
        expected.insert("blend-color".into(), (17, 1));
        expected.insert("blend-color-burn".into(), (63, 1));
    }
    if cfg!(windows) {
        expected.insert("radial-longer-hue".into(), (8, 1));
    } else if cfg!(target_os = "macos") {
        expected.insert("repeat-round".into(), (5730, 1));
    }
}
