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
