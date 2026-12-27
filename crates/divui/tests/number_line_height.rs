//! The height of lines with a unitless `line-height` against pinned Chromium
//! 147 (`tests/fidelity/fixtures/number-line-height-v1`, written by
//! `tools/qualification/capture_number_line_height_oracle.py`).

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/number-line-height-v1/chromium-linux.json");

#[test]
fn lines_are_as_high_as_chromes() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = Document::new(800, 600).unwrap();
    let mut boxes = Vec::new();
    for (size, heights) in oracle["sizes"].as_object().unwrap() {
        for (height, expected) in heights.as_object().unwrap() {
            for (lines, expected) in [1, 3].into_iter().zip(expected.as_array().unwrap()) {
                let element = Element::create(&document, "div").unwrap();
                element
                    .set_attribute("style", &format!("font-size:{size};line-height:{height}"))
                    .unwrap();
                for line in 0..lines {
                    if line > 0 {
                        let line_break = Element::create(&document, "br").unwrap();
                        element.append_child(&line_break).unwrap();
                    }
                    let text = document.create_text_node("a").unwrap();
                    element.append_node(&text).unwrap();
                }
                document.body().append_child(&element).unwrap();
                boxes.push((size, height, lines, expected.as_f64().unwrap(), element));
            }
        }
    }
    let count = boxes.len();
    let mut wrong = Vec::new();
    for (size, height, lines, expected, element) in boxes {
        let found = f64::from(element.bounding_rect().unwrap().unwrap().height);
        if found != expected {
            wrong.push(format!(
                "{size}/{height}, {lines} lines: {found}, Chrome {expected}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
