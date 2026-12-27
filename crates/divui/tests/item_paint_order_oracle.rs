//! The children of grids and flex containers are painted, and hit, in the
//! order of pinned Chromium 147: `order` moves items and positioned items, and
//! an absolutely positioned child counts as `order: 0` (CSS Grid 2, section
//! 6.3; CSS Flexbox 1, section 5.4).
//!
//! `tools/qualification/capture_item_paint_order_oracle.py` recorded the
//! `item-paint-order-v1` fixture.
#![cfg(feature = "testing")]

use div::{Document, Element};
use serde_json::Value;

const FIXTURE: &str =
    include_str!("../../../tests/fidelity/fixtures/item-paint-order-v1/chromium-linux.json");

fn append(document: &Document, parent: &Element, tree: &Value, boxes: &mut Vec<Element>) {
    let element = Element::create(document, "div").unwrap();
    // The red channel tells which box a pixel belongs to.
    let red = 10 * (boxes.len() + 1);
    let style = format!(
        "{}; background: rgb({red}, 0, 0)",
        tree[0].as_str().unwrap()
    );
    element.set_attribute("style", &style).unwrap();
    parent.append_child(&element).unwrap();
    boxes.push(element.clone());
    for child in &tree.as_array().unwrap()[1..] {
        append(document, &element, child, boxes);
    }
}

#[test]
fn the_box_on_top_is_chromiums() {
    let oracle: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut painted = Vec::new();
    let mut hit = Vec::new();
    for (name, case) in oracle["cases"].as_object().unwrap() {
        let document = Document::new(60, 60).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0").unwrap();
        let wrapper = Element::create(&document, "div").unwrap();
        let place = "position: absolute; left: 0; top: 0; width: 60px; height: 60px";
        wrapper.set_attribute("style", place).unwrap();
        body.append_child(&wrapper).unwrap();
        let mut boxes = Vec::new();
        append(&document, &wrapper, &case["tree"], &mut boxes);
        let expected = case["rects"].as_u64().unwrap() as usize;

        let frame = document.render_to_bitmap().unwrap();
        let red = usize::from(frame.pixels()[(20 * 60 + 20) * 4]);
        if red != 10 * (expected + 1) {
            painted.push(format!("{name}: {} for {expected}", red as isize / 10 - 1));
        }
        let top = document.hit_test(20.0, 20.0).unwrap();
        let index = top.and_then(|top| {
            boxes
                .iter()
                .position(|element| element.is_same_node(&top).unwrap())
        });
        if index != Some(expected) {
            hit.push(format!("{name}: {index:?} for {expected}"));
        }
    }
    assert!(
        painted.is_empty() && hit.is_empty(),
        "painted {} {painted:#?}\nhit {} {hit:#?}",
        painted.len(),
        hit.len()
    );
}
