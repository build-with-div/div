//! Where a `<button>` puts its content in the block direction, against
//! pinned Chromium 147.
//!
//! `tests/fidelity/fixtures/button-layout-v1/chromium-linux.json` comes from
//! `tools/qualification/capture_button_layout_oracle.py`. This test builds
//! each case's markup in Div, with native appearance on and off, and compares
//! every element's rectangle exactly.
use div::prelude::*;
use div::typed_style::{AspectRatio, RendererStyleValue, StyleValue};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/button-layout-v1/chromium-linux.json");

/// Builds the markup, which has only elements with double-quoted attributes
/// and no text, under a stage like the capture's. Returns the elements by id.
fn build(document: &Document, stage: &str, markup: &str) -> BTreeMap<String, Element> {
    let root = Element::create(document, "div").unwrap();
    root.set_attribute("style", stage).unwrap();
    document.body().append_child(&root).unwrap();
    let mut stack = vec![root];
    let mut ids = BTreeMap::new();
    for piece in markup.split('<').filter(|piece| !piece.is_empty()) {
        let tag = piece.strip_suffix('>').expect("one tag per piece");
        if tag.starts_with('/') {
            stack.pop().unwrap();
            continue;
        }
        let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
        let element = Element::create(document, name).unwrap();
        while let Some((attribute, after)) = rest.trim_start().split_once("=\"") {
            let (value, after) = after.split_once('"').unwrap();
            element.set_attribute(attribute, value).unwrap();
            // Div's parser has no `aspect-ratio` literal, so the cases' one
            // ratio is set as its typed value.
            if value.contains("aspect-ratio:") {
                assert!(value.contains("aspect-ratio:1 / 1;"));
                let ratio = AspectRatio {
                    ratio: (1.0, 1.0),
                    auto_flag: false,
                };
                element
                    .set_property(
                        StyleProperty::AspectRatio,
                        StyleValue::Renderer(RendererStyleValue::AspectRatio(Some(ratio))),
                    )
                    .unwrap();
            }
            if attribute == "id" {
                ids.insert(value.to_owned(), element.clone());
            }
            rest = after;
        }
        stack.last().unwrap().append_child(&element).unwrap();
        stack.push(element);
    }
    assert_eq!(stack.len(), 1, "unclosed markup");
    ids
}

#[test]
fn button_content_is_placed_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let stage = oracle["stage"].as_str().unwrap();
    let mut failures = Vec::new();
    for case in oracle["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        for appearance in ["auto", "none"] {
            let document = Document::with_viewport_metrics(
                ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
            )
            .unwrap();
            document.body().set_attribute("style", "margin: 0").unwrap();
            let ids = build(&document, stage, case["markup"].as_str().unwrap());
            if let Some(button) = ids.get("button") {
                button.set_native_appearance(appearance == "auto").unwrap();
            }
            let expected = case[appearance].as_object().unwrap();
            assert_eq!(
                expected.keys().collect::<Vec<_>>(),
                ids.keys().collect::<Vec<_>>(),
                "{name}: ids"
            );
            for (id, expected) in expected {
                let rect = ids[id].bounding_rect().unwrap().expect("a box");
                let actual = json!([
                    f64::from(rect.x),
                    f64::from(rect.y),
                    f64::from(rect.width),
                    f64::from(rect.height)
                ]);
                let expected = json!(expected
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_f64().unwrap())
                    .collect::<Vec<_>>());
                if actual != expected {
                    failures.push(format!(
                        "{name}/{id} ({appearance}): Chromium {expected}, Div {actual}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
