//! Widths in `ch`, `ex` and `lh` at real scale factors against pinned
//! Chromium 147 (`tests/fidelity/fixtures/font-relative-units-v1`, written by
//! `tools/qualification/capture_font_relative_units_oracle.py`).

#[path = "support/mac_units.rs"]
mod mac_units;
#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::FontFaceDescriptor;
use serde_json::Value;

#[cfg(windows)]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/font-relative-units-v1/chromium-windows.json");
#[cfg(not(windows))]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/font-relative-units-v1/chromium-linux.json");
const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");

#[test]
fn widths_in_font_units_are_chromes() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let units = oracle["widths"].as_array().unwrap();
    let mut wrong = Vec::new();
    for row in oracle["rows"].as_array().unwrap() {
        let scale = row["scale"].as_f64().unwrap();
        let (size, height) = (&row["font_size"], &row["line_height"]);
        let (size, height) = (size.as_str().unwrap(), height.as_str().unwrap());
        let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, scale).unwrap();
        let document = Document::with_viewport_metrics(viewport).unwrap();
        document
            .register_font_face(AHEM, FontFaceDescriptor::new("Units"))
            .unwrap();
        let parent = Element::create(&document, "div").unwrap();
        parent
            .set_attribute(
                "style",
                &format!("font-family:Units;font-size:{size};line-height:1.5"),
            )
            .unwrap();
        document.body().append_child(&parent).unwrap();
        for (unit, expected) in units.iter().zip(row["widths"].as_array().unwrap()) {
            let unit = unit.as_str().unwrap();
            let element = Element::create(&document, "div").unwrap();
            element
                .set_attribute("style", &format!("line-height:{height};width:{unit}"))
                .unwrap();
            parent.append_child(&element).unwrap();
            let found = f64::from(element.bounding_rect().unwrap().unwrap().width);
            let expected = mac_units::width(size, height, unit, expected.as_f64().unwrap());
            if found != expected {
                wrong.push(format!(
                    "{scale}x {size}/{height}, {unit}: {found}, Chrome {expected}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
