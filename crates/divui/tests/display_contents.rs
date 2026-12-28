//! What `display: contents` computes to on each element, against pinned
//! Chromium 147 (`tests/fidelity/fixtures/display-contents-v1`, written by
//! `tools/qualification/capture_display_contents_oracle.py`).

use div::{Document, Element, Namespace};
use div_style::Display;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/display-contents-v1/chromium-linux.json");

/// Elements that compute as in Chromium, but for which Div reports a box.
const BOX_GAPS: &[&str] = &["dialog"];

#[test]
fn display_contents_computes_as_in_pinned_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let document = Document::new(200, 200).unwrap();
    let mut wrong = Vec::new();
    for row in oracle["computed"].as_array().unwrap() {
        let path = row[0].as_str().unwrap();
        let mut elements = vec![document.body()];
        for name in path.split(' ') {
            let (namespace, name) = match name.split_once(':') {
                Some(("svg", name)) => (Namespace::Svg, name),
                Some((_, name)) => (Namespace::MathMl, name),
                None => (Namespace::Html, name),
            };
            let element = Element::create_ns(&document, namespace, name).unwrap();
            elements.last().unwrap().append_child(&element).unwrap();
            elements.push(element);
        }
        let element = elements.last().unwrap();
        element.set_attribute("style", "display: contents").unwrap();
        let expected = match row[1].as_str().unwrap() {
            "contents" => Display::Contents,
            "none" => Display::None,
            other => panic!("{path}: {other}"),
        };
        let display = element.computed_style().unwrap().display;
        assert_eq!(row[2], 0, "{path} has a box in Chromium");
        let has_box = element.bounding_rect().unwrap().is_some();
        if display != expected || has_box != BOX_GAPS.contains(&path) {
            wrong.push(format!(
                "{path}: {display:?}, not {expected:?}; has a box: {has_box}"
            ));
        }
        elements[1].remove().unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
