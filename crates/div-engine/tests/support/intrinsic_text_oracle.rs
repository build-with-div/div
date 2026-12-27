//! Exact CSS-pixel geometry from the pinned Chrome capture.

use serde_json::Value;
use std::sync::OnceLock;

const SOURCE: &str =
    include_str!("../../../../tests/fidelity/fixtures/intrinsic-text-v1/chromium-linux.json");

pub fn results() -> &'static Value {
    static DOCUMENT: OnceLock<Value> = OnceLock::new();
    &DOCUMENT.get_or_init(|| serde_json::from_str(SOURCE).unwrap())["results"]
}

pub fn size(value: &Value) -> (f32, f32) {
    (
        value[0].as_f64().unwrap() as f32,
        value[1].as_f64().unwrap() as f32,
    )
}
