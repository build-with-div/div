//! The oof-layout-v1 oracle: modal dialogs, fixed boxes and content-sized
//! absolutely positioned boxes are where pinned Chromium 147 puts them,
//! whatever container they are in.
//!
//! `tools/qualification/capture_oof_layout_oracle.py` recorded the border box
//! of each measured element of `tests/fidelity/fixtures/oof-layout-v1/cases.json`.
//! This test builds the same trees and compares the boxes exactly. The cases
//! Div lays out otherwise are listed in `div-gaps.json` with the reason, and
//! the test fails when that list is out of date in either direction.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::BTreeMap;

use div::{Document, Element};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/oof-layout-v1/chromium-linux.json");
const CASES: &str = include_str!("../../../tests/fidelity/fixtures/oof-layout-v1/cases.json");
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/oof-layout-v1/div-gaps.json");

type Named = Vec<(String, Element)>;

fn build(
    document: &Document,
    node: &Value,
    measured: &mut Named,
    dialogs: &mut Vec<Element>,
) -> Element {
    let tag = node["tag"].as_str().unwrap();
    let element = Element::create(document, tag).unwrap();
    element
        .set_attribute("style", node["style"].as_str().unwrap())
        .unwrap();
    if let Some(name) = node["measure"].as_str() {
        measured.push((name.to_owned(), element.clone()));
    }
    if tag == "dialog" {
        dialogs.push(element.clone());
    }
    for child in node["children"].as_array().into_iter().flatten() {
        match child.as_str() {
            Some(text) => element.append_text_node(text).unwrap(),
            None => element
                .append_child(&build(document, child, measured, dialogs))
                .unwrap(),
        }
    }
    element
}

fn measure(case: &Value, width: i32, height: i32) -> BTreeMap<String, Option<[f64; 4]>> {
    let document = Document::new(width, height).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let (mut measured, mut dialogs) = (Vec::new(), Vec::new());
    for node in case["tree"].as_array().unwrap() {
        body.append_child(&build(&document, node, &mut measured, &mut dialogs))
            .unwrap();
    }
    for dialog in &dialogs {
        dialog.show_modal().unwrap();
    }
    measured
        .into_iter()
        .map(|(name, element)| {
            let rect = element.bounding_rect().unwrap();
            let edges = rect.map(|r| [r.x, r.y, r.width, r.height].map(f64::from));
            (name, edges)
        })
        .collect()
}

#[test]
fn out_of_flow_boxes_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let gaps: BTreeMap<String, String> = serde_json::from_str(GAPS).unwrap();
    let viewport = [0, 1].map(|axis| cases["viewport"][axis].as_u64().unwrap() as i32);
    let cases = cases["cases"].as_array().unwrap();
    assert_eq!(oracle["cases"].as_object().unwrap().len(), cases.len());
    let mut problems = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let expected: BTreeMap<String, Option<[f64; 4]>> =
            serde_json::from_value(oracle["cases"][name].clone()).unwrap();
        let actual = measure(case, viewport[0], viewport[1]);
        match (actual == expected, gaps.contains_key(name)) {
            (false, false) => problems.push(format!(
                "{name}\n  div    {actual:?}\n  chrome {expected:?}"
            )),
            (true, true) => problems.push(format!("{name} matches now: remove its gap")),
            _ => {}
        }
    }
    for name in gaps.keys() {
        if !cases.iter().any(|case| case["name"] == name.as_str()) {
            problems.push(format!("{name}: a gap without a case"));
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems\n{}",
        problems.len(),
        problems.join("\n")
    );
}
