//! The Linux UA capture uses different system font metrics. Only the
//! measured boxes and marker ink differ on M1. Keep all style checks.
use std::collections::BTreeMap;

pub fn samples(suite: &str) -> BTreeMap<&'static str, &'static str> {
    let mut rows = BTreeMap::new();
    if cfg!(target_os = "macos") && suite == "tests/fidelity/fixtures/ua-defaults-v1" {
        for line in include_str!("macos-ua.txt").lines() {
            let (key, value) = line.split_once('\t').unwrap();
            assert!(rows.insert(key, value).is_none());
        }
    }
    rows
}
