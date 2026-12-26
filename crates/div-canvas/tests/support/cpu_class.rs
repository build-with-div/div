//! The class of this CPU, for results that differ between the makers of CPUs
//! (`rcpps.rs` says why). `cpu-classes.json` in `canvas-traces-v1` names the
//! fingerprint of each class. A CPU with another fingerprint is no class and
//! its test fails: no skip, no nearest class, no tolerance.

#[path = "rcpps.rs"]
pub mod rcpps;

use serde_json::Value;

/// The fingerprints and the names in the `classes` of a `cpu-classes.json`.
pub fn classes(json: &Value) -> Vec<(u64, String)> {
    json["classes"]
        .as_object()
        .expect("classes")
        .iter()
        .map(|(fingerprint, class)| {
            (
                u64::from_str_radix(fingerprint, 16).expect("hex fingerprint"),
                class.as_str().expect("class name").to_owned(),
            )
        })
        .collect()
}

/// The one class `fingerprint` selects, or why there is none.
pub fn class_for(classes: &[(u64, String)], fingerprint: Option<u64>) -> Result<&str, String> {
    let Some(fingerprint) = fingerprint else {
        return Err("no RCPPS fingerprint on this CPU (no AVX)".to_owned());
    };
    let mut matching = classes.iter().filter(|(f, _)| *f == fingerprint);
    match (matching.next(), matching.next()) {
        (Some((_, class)), None) => Ok(class),
        (None, _) => Err(format!(
            "unknown RCPPS fingerprint {fingerprint:016x}: no Chromium oracle for this CPU class"
        )),
        (Some(_), Some(_)) => Err(format!(
            "RCPPS fingerprint {fingerprint:016x} names more than one class"
        )),
    }
}
