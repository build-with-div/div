//! Boxes placed in grid containers' padding boxes and areas, and boxes sized
//! by atomic inlines, against pinned Chromium 147.
//!
//! The JSON under `tests/fidelity/fixtures/grid-abspos-v1` and
//! `atomic-inline-sizes-v1` comes from
//! `tools/qualification/capture_box_layout_oracle.py`. Each test builds each
//! case's markup in Div and compares every element's rectangle exactly.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Builds the markup, which has only elements with double-quoted attributes
/// and no text, under a stage like the capture's. Returns the elements by id.
fn build(document: &Document, stage: &str, markup: &str) -> BTreeMap<String, Element> {
    let root = Element::create(document, "div").unwrap();
    root.set_attribute("style", stage).unwrap();
    document.body().append_child(&root).unwrap();
    let mut stack = vec![root];
    let mut ids = BTreeMap::new();
    let mut scrolled = Vec::new();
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
            if attribute == "data-scroll" {
                let (x, y) = value.split_once(',').unwrap();
                scrolled.push((element.clone(), x.parse().unwrap(), y.parse().unwrap()));
            } else {
                element.set_attribute(attribute, value).unwrap();
            }
            if attribute == "id" {
                ids.insert(value.to_owned(), element.clone());
            }
            rest = after;
        }
        stack.last().unwrap().append_child(&element).unwrap();
        if !matches!(name, "img" | "input") {
            stack.push(element);
        }
    }
    assert_eq!(stack.len(), 1, "unclosed markup");
    for (element, x, y) in scrolled {
        element.scroll_to(x, y).unwrap();
    }
    ids
}

fn compare(oracle: &str) {
    let oracle: Value = serde_json::from_str(oracle).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let stage = oracle["stage"].as_str().unwrap();
    let mut failures = Vec::new();
    let cases = oracle["cases"].as_array().unwrap();
    let mut failed = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        )
        .unwrap();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let ids = build(&document, stage, case["markup"].as_str().unwrap());
        let expected = case["boxes"].as_object().unwrap();
        assert_eq!(
            expected.keys().collect::<Vec<_>>(),
            ids.keys().collect::<Vec<_>>(),
            "{name}: ids"
        );
        let before = failures.len();
        for (id, expected) in expected {
            let Some(rect) = ids[id].bounding_rect().unwrap() else {
                failures.push(format!("{name}/{id}: Div has no box"));
                continue;
            };
            let actual = json!([rect.x, rect.y, rect.width, rect.height].map(f64::from));
            let expected = json!(expected
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect::<Vec<_>>());
            if actual != expected {
                failures.push(format!("{name}/{id}: Chromium {expected}, Div {actual}"));
            }
        }
        failed += usize::from(failures.len() > before);
    }
    assert!(
        failures.is_empty(),
        "{failed} of {} cases differ\n{}",
        cases.len(),
        failures.join("\n")
    );
}

#[test]
fn positioned_boxes_in_grid_containers_are_placed_as_in_chromium() {
    compare(include_str!(
        "../../../tests/fidelity/fixtures/grid-abspos-v1/chromium-linux.json"
    ));
}

#[test]
fn boxes_sized_by_atomic_inlines_are_as_wide_as_in_chromium() {
    compare(include_str!(
        "../../../tests/fidelity/fixtures/atomic-inline-sizes-v1/chromium-linux.json"
    ));
}
