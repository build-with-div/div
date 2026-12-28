//! Boxes placed in grid containers' padding boxes and areas, and boxes sized
//! by atomic inlines, against pinned Chromium 147.
//!
//! The JSON under `tests/fidelity/fixtures/grid-abspos-v1` and
//! `atomic-inline-sizes-v1` comes from
//! `tools/qualification/capture_box_layout_oracle.py`, and `intrinsic-limits-v1`
//! from `capture_intrinsic_limits_oracle.py`. Each test builds each case's
//! markup in Div and compares every element's rectangle exactly.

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
    compare_except(oracle, |_| &[]);
}

/// Compares every box of every case. `gap` names the boxes of a case that are
/// known to differ. They must differ, so a gap that closes leaves the list.
fn compare_except(oracle: &str, gap: impl Fn(&str) -> &'static [&'static str]) {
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
        let gap = gap(name);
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
            let differs = actual != expected;
            if differs && !gap.contains(&id.as_str()) {
                failures.push(format!("{name}/{id}: Chromium {expected}, Div {actual}"));
            } else if !differs && gap.contains(&id.as_str()) {
                failures.push(format!("{name}/{id}: a named gap that no longer differs"));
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

/// The boxes of `intrinsic-limits-v1` that differ in Div.
fn intrinsic_limits_gap(case: &str) -> &'static [&'static str] {
    let (name, width) = case.split_once('/').unwrap();
    match name {
        // The content-based width of a wrapping column ignores a percentage
        // `height` or `max-height`, also where it is definite.
        "column-h-percent" | "column-maxh-percent" if width != "min" => &["w"],
        // An item shrinks from its base size limited by `max-width`; in
        // Chromium it shrinks from the unlimited one.
        "item-row-maxw50" | "item-row-maxw50-negative-margin" if width == "min" => &["a", "b"],
        // The automatic minimum height of an item in a wrapping column is
        // that of its content on one line, also where the item's width puts
        // the content on two.
        "item-column-wrap-maxw10-border-box" => &["a", "b"],
        // A column that has its height from `aspect-ratio` alone is at least
        // as high as its items, so they don't shrink.
        "limits-column-ratio" | "limits-column-reverse-ratio" if width == "shrink" => {
            &["i0", "i1", "i2", "w"]
        }
        // A row that has it from there is as high as its items' content, also
        // where their `min-height: 0` lets them be lower.
        "limits-row-ratio" | "limits-row-ratio-minh80" if width == "basis" => &["p", "w"],
        "limits-row-wrap-ratio-minh80" if width == "basis" => &["w"],
        "item-column-wrap-maxw100" if width == "min" => &["a"],
        "item-column-wrap-maxw50"
        | "item-column-wrap-w80-maxw50"
        | "item-column-wrap-w50-maxw80"
        | "item-column-wrap-maxw30"
        | "item-column-wrap-maxw0"
        | "item-column-wrap-w80-maxw50-padding"
        | "item-column-wrap-w80-maxw50-border-box"
        | "item-column-wrap-w80-maxw50-margin"
        | "item-column-wrap-maxw50-negative-margin"
        | "item-column-wrap-w80-maxw-percent"
        | "item-column-wrap-w-max-maxw50" => &["a"],
        _ => &[],
    }
}

/// The sizes and limits of `capture_intrinsic_limits_oracle.py`.
#[test]
fn sizes_and_limits_change_content_based_widths_as_in_chromium() {
    compare_except(
        include_str!("../../../tests/fidelity/fixtures/intrinsic-limits-v1/chromium-windows.json"),
        intrinsic_limits_gap,
    );
}
