//! The everyday-css-boxes-v1 oracle: `zoom`, 3D scenes, `transform-box`,
//! clips, `field-sizing` and generated boxes are where pinned Chromium 147
//! puts them, and the pointer finds the same element.
//!
//! `tools/qualification/capture_everyday_css_boxes_oracle.py` recorded the
//! rectangles, sizes and hits. A case that differs is listed in
//! `div-gaps.json` with the reason; the test fails when that list is out of
//! date in either direction.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::{BTreeMap, BTreeSet};

use div::{stylesheet, Document, Element};

const FIXTURE: &str = "../../tests/fidelity/fixtures/everyday-css-boxes-v1";

// The sheets of `cases.json`, whose text a macro cannot read.
stylesheet!(flow {
    .a::before { content: ""; display: block; height: 15px; width: 30px }
    .a::after { content: ""; display: block; height: 7px; margin-top: 3px; width: 10% }
});
stylesheet!(absolute {
    .a::before { content: ""; position: absolute; inset: -10px -20px auto auto; width: 40px; height: 40px }
    .a:hover::before { width: 1px }
});
stylesheet!(grid {
    .a::before, .a::after { content: ""; height: 25px }
});

fn read(name: &str) -> serde_json::Value {
    let path = std::path::Path::new(FIXTURE).join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn build(document: &Document, parent: &Element, node: &serde_json::Value, all: &mut Vec<Element>) {
    let element = Element::create(document, node[0].as_str().unwrap()).unwrap();
    all.push(element.clone());
    for (name, value) in node[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    match &node[2] {
        serde_json::Value::String(text) => {
            element.create_text_child(text).unwrap();
        }
        children => {
            for child in children.as_array().unwrap() {
                build(document, &element, child, all);
            }
        }
    }
    parent.append_child(&element).unwrap();
}

/// What Div puts elsewhere than Chromium.
fn differences(name: &str, case: &serde_json::Value, expected: &serde_json::Value) -> Vec<String> {
    let document = Document::new(640, 360).unwrap();
    match name {
        "before-after" => drop(document.adopt_stylesheet(&flow::SHEET).unwrap()),
        "before-abs" => drop(document.adopt_stylesheet(&absolute::SHEET).unwrap()),
        "before-grid" => drop(document.adopt_stylesheet(&grid::SHEET).unwrap()),
        _ => assert_eq!(case["sheet"], "", "{name}"),
    }
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let mut all = Vec::new();
    for node in case["tree"].as_array().unwrap() {
        build(&document, &body, node, &mut all);
    }
    for (index, element) in all.iter().enumerate() {
        element
            .set_attribute("data-index", &index.to_string())
            .unwrap();
    }
    let mut wrong = Vec::new();
    for (index, (element, box_)) in all
        .iter()
        .zip(expected["boxes"].as_array().unwrap())
        .enumerate()
    {
        let rect = element.bounding_rect().unwrap().unwrap();
        let chromium: [f32; 4] = serde_json::from_value(box_["rect"].clone()).unwrap();
        let div = [rect.x, rect.y, rect.width, rect.height];
        // Chromium maps a turned box in single precision.
        if div.iter().zip(chromium).any(|(a, b)| (a - b).abs() > 2e-4) {
            wrong.push(format!("{index}: Chromium at {chromium:?}, Div at {div:?}"));
        }
        for (kind, div) in [
            (
                "offset",
                [
                    element.offset_width().unwrap(),
                    element.offset_height().unwrap(),
                ],
            ),
            (
                "client",
                [
                    element.client_width().unwrap(),
                    element.client_height().unwrap(),
                ],
            ),
        ] {
            let chromium: [i32; 2] = serde_json::from_value(box_[kind].clone()).unwrap();
            if div != chromium {
                wrong.push(format!(
                    "{index}: Chromium's {kind} size {chromium:?}, Div's {div:?}"
                ));
            }
        }
    }
    for (point, hit) in case["points"]
        .as_array()
        .unwrap()
        .iter()
        .zip(expected["hits"].as_array().unwrap())
    {
        let at = |axis: usize| point[axis].as_f64().unwrap() as f32;
        let found = document
            .hit_test(at(0), at(1))
            .unwrap()
            .and_then(|element| {
                let attributes = element.attributes().unwrap();
                let index = attributes.iter().find(|(name, _)| name == "data-index");
                index.map(|(_, value)| value.parse::<i64>().unwrap())
            });
        if found.unwrap_or(-1) != hit.as_i64().unwrap() {
            wrong.push(format!("{point}: Chromium hits {hit}, Div {found:?}"));
        }
    }
    wrong
}

#[test]
fn boxes_are_where_chromium_puts_them() {
    let cases = read("cases.json");
    let oracle = read("chromium-linux.json");
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let gaps: BTreeMap<String, String> = serde_json::from_value(read("div-gaps.json")).unwrap();
    let mut report = Vec::new();
    let mut found = BTreeSet::new();
    for (name, case) in cases.as_object().unwrap() {
        let wrong = differences(name, case, &oracle["results"][name]);
        if !wrong.is_empty() {
            found.insert(name.clone());
            if !gaps.contains_key(name) {
                report.push(format!("{name}:\n  {}", wrong.join("\n  ")));
            }
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
    let closed: Vec<_> = gaps.keys().filter(|name| !found.contains(*name)).collect();
    assert!(closed.is_empty(), "no longer gaps: {closed:?}");
}
