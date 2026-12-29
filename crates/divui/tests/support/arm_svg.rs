//! Skia image sampling against x64 captures, 29 December 2026.
//! Both runners gave the same pattern counts as the direct SVG replay.

use std::collections::BTreeMap;

pub fn extend(set: &str, listed: &mut BTreeMap<String, (usize, u8)>) {
    if !cfg!(target_arch = "aarch64") {
        return;
    }
    match set {
        "svg-paint-v4" => {
            let patterns = if cfg!(target_os = "macos") {
                assert_eq!(listed.remove("svg-paint-v4 2x rad/focal"), Some((2, 1)));
                include_str!("macos-patterns.txt")
            } else {
                include_str!("../../../../tests/fidelity/fixtures/svg-paint-v4/arm64-patterns.txt")
            };
            for line in patterns.lines().filter(|line| !line.starts_with('#')) {
                let mut fields = line.rsplitn(3, ' ');
                let max = fields.next().unwrap().parse().unwrap();
                let count = fields.next().unwrap().parse().unwrap();
                let key = format!("{set} {}", fields.next().unwrap());
                assert!(listed.insert(key, (count, max)).is_none());
            }
        }
        "svg-image-v1" if cfg!(target_os = "linux") => {
            for (scale, count) in [(1, 297), (2, 918)] {
                let key = format!("{set} {scale}x background/repeat");
                assert!(listed.insert(key, (count, 1)).is_none());
            }
        }
        _ => {}
    }
}
