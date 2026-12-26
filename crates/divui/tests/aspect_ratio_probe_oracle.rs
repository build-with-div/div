//! Boxes with `aspect-ratio` against pinned Chromium 147: flex items whose
//! `height` is `auto` or a percentage of an indefinite container height, and
//! their block and shrink-to-fit counterparts.
//!
//! `tests/fidelity/fixtures/aspect-ratio-probe-v1` holds the cases and
//! Chromium's results (its README gives their provenance). This test builds
//! each case the same way and requires Chromium's four sizes exactly. The
//! boxes use no text, so every platform compares every case.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::typed_style::{parse_literal, AspectRatio, RendererStyleValue, StyleValue};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/aspect-ratio-probe-v1/cases.json");
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/aspect-ratio-probe-v1/chromium-linux.json");

fn set(element: &Element, name: &str, literal: &str) {
    // Div's parser has no `aspect-ratio` literal, so a ratio is set as its
    // typed value.
    if name == "aspect-ratio" {
        let (width, height) = literal.split_once('/').unwrap();
        let ratio = AspectRatio {
            ratio: (
                width.trim().parse().unwrap(),
                height.trim().parse().unwrap(),
            ),
            auto_flag: false,
        };
        element
            .set_property(
                StyleProperty::AspectRatio,
                StyleValue::Renderer(RendererStyleValue::AspectRatio(Some(ratio))),
            )
            .unwrap();
        return;
    }
    let property = StyleProperty::from_css_name(name).unwrap();
    element
        .set_property(property, parse_literal(property, literal).unwrap())
        .unwrap();
}

fn set_declarations(element: &Element, declarations: &str) {
    for declaration in declarations
        .split(';')
        .filter(|text| !text.trim().is_empty())
    {
        let (name, value) = declaration.split_once(':').unwrap();
        set(element, name.trim(), value.trim());
    }
}

fn child(document: &Document, parent: &Element, declarations: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    set_declarations(&element, declarations);
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn aspect_ratio_boxes_match_chromium() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["devicePixelRatio"], 1);
    let results = oracle["results"].as_array().unwrap();
    let specs = cases["cases"].as_array().unwrap();
    assert_eq!(results.len(), specs.len());
    assert_eq!(results.len(), 30);
    let mut differences = Vec::new();
    for (spec, result) in specs.iter().zip(results) {
        let id = spec[0].as_str().unwrap();
        assert_eq!(result[0].as_str().unwrap(), id);
        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        set(&body, "margin", "0px");
        let wrapper = child(
            &document,
            &body,
            "position:absolute;left:0px;top:0px;width:800px;height:400px;overflow:hidden",
        );
        let parent = child(
            &document,
            &wrapper,
            cases["parents"][spec[1].as_str().unwrap()]
                .as_str()
                .unwrap(),
        );
        let target = child(
            &document,
            &parent,
            &format!("aspect-ratio:2/1;{}", spec[2].as_str().unwrap()),
        );
        let content = cases["contents"][spec[3].as_str().unwrap()]
            .as_array()
            .unwrap();
        let (host, items) = match content.as_slice() {
            [outer, items] => (child(&document, &target, outer[0].as_str().unwrap()), items),
            [items] => (target.clone(), items),
            _ => panic!("{id}: unexpected content"),
        };
        for item in items.as_array().unwrap() {
            child(&document, &host, item.as_str().unwrap());
        }
        let own = target.bounding_rect().unwrap().unwrap();
        let outer = parent.bounding_rect().unwrap().unwrap();
        let mut what = Vec::new();
        for (label, actual, column) in [
            ("width", own.width, 1),
            ("height", own.height, 2),
            ("parent width", outer.width, 3),
            ("parent height", outer.height, 4),
        ] {
            let expected = result[column].as_f64().unwrap();
            if actual as f64 != expected {
                what.push(format!("{label} {actual} (Chromium {expected})"));
            }
        }
        if !what.is_empty() {
            differences.push(format!("{id}: {}", what.join("; ")));
        }
    }
    assert!(
        differences.is_empty(),
        "differences from Chromium:\n{}",
        differences.join("\n")
    );
}
