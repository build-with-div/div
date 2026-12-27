//! What pinned Chromium reports at real zoom, from `device-pixel-boxes-v1`
//! (`tools/qualification/capture_device_pixel_boxes_oracle.py`).
#![allow(dead_code)] // Each test uses a part of it.

use serde_json::Value;
use std::sync::OnceLock;

const FIXTURE: &str =
    include_str!("../../../../tests/fidelity/fixtures/device-pixel-boxes-v1/chromium-linux.json");

fn recorded(scale: f64, case: &str, step: &str) -> &'static Value {
    static DOCUMENT: OnceLock<Value> = OnceLock::new();
    let document = DOCUMENT.get_or_init(|| serde_json::from_str(FIXTURE).unwrap());
    let mut page = &document["scales"][scale.to_string()];
    for name in case.split('/') {
        page = &page[name];
    }
    let value = &page[step];
    assert!(
        !value.is_null(),
        "nothing recorded for {case} {step} at {scale}"
    );
    value
}

fn numbers(value: &Value) -> Vec<f64> {
    let list = value.as_array().unwrap().iter();
    // `getComputedStyle` gives the opacity as a string.
    list.map(|item| {
        item.as_f64()
            .unwrap_or_else(|| item.as_str().unwrap().parse().unwrap())
    })
    .collect()
}

/// The numbers of one step, as the page read them.
pub fn values(scale: f64, case: &str, step: &str) -> Vec<f64> {
    numbers(recorded(scale, case, step))
}

fn rect(value: &Value) -> [f32; 4] {
    // The page's doubles are single precision values.
    let list: Vec<f32> = numbers(value).iter().map(|value| *value as f32).collect();
    list.try_into().unwrap()
}

/// `getBoundingClientRect`: x, y, width and height.
pub fn bounds(scale: f64, case: &str, step: &str) -> [f32; 4] {
    rect(recorded(scale, case, step))
}

/// `getClientRects`.
pub fn rects(scale: f64, case: &str, step: &str) -> Vec<[f32; 4]> {
    let list = recorded(scale, case, step).as_array().unwrap();
    list.iter().map(rect).collect()
}
