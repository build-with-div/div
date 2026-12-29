//! M1 text differences from the Linux recording. Compare the whole
//! rectangle when CoreText supplies a different glyph advance or x-height.
use serde_json::{json, Value};

pub fn overline(group: &str, scale: f64, name: &str) -> Option<Value> {
    if !cfg!(target_os = "macos") || group != "raised" || scale != 1.0 {
        return None;
    }
    match name {
        "overline|middle" => Some(json!([40, 46, 87, 49])),
        "overline|middle-only" => Some(json!([40, 47, 87, 49])),
        "overline|middle-small" => Some(json!([40, 46, 79, 53])),
        "overline|middle-small-only" => Some(json!([40, 51, 70, 53])),
        _ => None,
    }
}

pub fn boxes(name: &str, tag: &str) -> Option<Value> {
    (cfg!(target_os = "macos") && name == "wrap-b-cjk" && matches!(tag, "b" | "span"))
        .then(|| json!([[8320, 2560, 9629, 3200], [6400, 3200, 9017, 3840]]))
}
