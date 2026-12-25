//! Pinned Chromium 147's grids of plain boxes (the `grid-layout-v1` fixture):
//! lines by number and name, areas, the implicit grid, automatic placement,
//! positioned children, baselines, subgrids and writing modes.
//!
//! The trees are built from their CSS text through the public API, and every
//! box must have Chromium's rectangle, exactly. `GRID_CASE=name` prints one
//! case, or the cases whose names start with `name`.

use div::prelude::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/grid-layout-v1/chromium-linux.json");

fn append(document: &Document, parent: &Element, tree: &Value, boxes: &mut Vec<Element>) {
    let tree = tree.as_array().unwrap();
    let element = Element::create(document, "div").unwrap();
    for declaration in tree[0].as_str().unwrap().split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            assert!(declaration.trim().is_empty(), "{declaration}");
            continue;
        };
        element
            .set_style(name.trim(), value.trim())
            .unwrap_or_else(|error| panic!("{declaration}: {error:?}"));
    }
    // The capture's headless Chromium draws no scrollbars.
    element.set_style("scrollbar-width", "none").unwrap();
    parent.append_child(&element).unwrap();
    boxes.push(element.clone());
    for child in &tree[1..] {
        append(document, &element, child, boxes);
    }
}

fn style(element: &Element, declarations: &[(&str, &str)]) {
    for (name, value) in declarations {
        element.set_style(name, value).unwrap();
    }
}

fn layout(tree: &Value) -> Vec<[f64; 4]> {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(640.0, 480.0, 1.0).unwrap()).unwrap();
    app.mount(|| view! { <div></div> }).unwrap();
    let document = app.document();
    let body = document.body();
    style(&body, &[("margin", "0")]);
    let wrapper = body.first_child().unwrap().unwrap();
    style(
        &wrapper,
        &[
            ("position", "absolute"),
            ("left", "0"),
            ("top", "0"),
            ("width", "600px"),
            ("height", "400px"),
        ],
    );
    let mut boxes = Vec::new();
    append(&document, &wrapper, tree, &mut boxes);
    boxes
        .iter()
        .map(|element| {
            let rect = element.bounding_rect().unwrap().unwrap();
            [rect.x, rect.y, rect.width, rect.height].map(f64::from)
        })
        .collect()
}

#[test]
fn grids_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let only = std::env::var("GRID_CASE").ok();
    let mut different = Vec::new();
    for (name, case) in oracle["cases"].as_object().unwrap() {
        if only.as_ref().is_some_and(|only| !name.starts_with(only.as_str())) {
            continue;
        }
        let expected: Vec<[f64; 4]> = serde_json::from_value(case["rects"].clone()).unwrap();
        let tree = &case["tree"];
        let actual = std::panic::catch_unwind(|| layout(tree));
        // This grid sits on a line of text, whose height depends on the font.
        let relative = |rects: &[[f64; 4]]| -> Vec<[f64; 4]> {
            let top = rects[1][1];
            let moved = rects[1..].iter().map(|[x, y, w, h]| [*x, y - top, *w, *h]);
            moved.collect()
        };
        let same = |actual: &Vec<[f64; 4]>| {
            *actual == expected
                || name == "subgrid-inline-grid" && relative(actual) == relative(&expected)
        };
        if actual.as_ref().is_ok_and(same) {
            continue;
        }
        if only.is_some() {
            println!("{name}\n  {tree}\n  chromium {expected:?}\n  div      {actual:?}");
        }
        different.push(name.as_str());
    }
    println!("different: {} {}", different.len(), different.join(" "));
    assert!(different.is_empty(), "{} cases differ", different.len());
}
