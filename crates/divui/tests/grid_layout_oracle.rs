//! Pinned Chromium 147's grids of plain boxes (the `grid-layout-v1` fixture):
//! lines by number and name, areas, the implicit grid, automatic placement,
//! positioned children, baselines, subgrids and writing modes.
//!
//! The trees are built from their CSS text through the public API, and every
//! box must have Chromium's rectangle, exactly. `GRID_CASE=name` prints one
//! case, or the cases whose names start with `name`.

use div::prelude::*;
use serde_json::Value;

const GRIDS: &str =
    include_str!("../../../tests/fidelity/fixtures/grid-layout-v1/chromium-linux.json");
const POSITIONED: &str =
    include_str!("../../../tests/fidelity/fixtures/positioned-alignment-v1/chromium-linux.json");
const CONTENT: &str =
    include_str!("../../../tests/fidelity/fixtures/content-sized-items-v1/chromium-linux.json");
const CONTENT_GAPS: &str =
    include_str!("../../../tests/fidelity/fixtures/content-sized-items-v1/div-gaps.json");
const INTRINSIC: &str =
    include_str!("../../../tests/fidelity/fixtures/grid-intrinsic-v1/chromium-linux.json");
const RATIOS: &str =
    include_str!("../../../tests/fidelity/fixtures/grid-ratio-v1/chromium-linux.json");

/// Chromium's grids have 10,000,000 lines on each side, and Div's 1,000,000.
const BEYOND_THE_LINE_LIMIT: [&str; 3] = ["implicit-far-0", "implicit-far-3", "implicit-far-4"];

fn append(document: &Document, parent: &Element, tree: &Value, boxes: &mut Vec<Element>) {
    let tree = tree.as_array().unwrap();
    let mut declarations = tree[0].as_str().unwrap();
    let canvas = declarations
        .strip_prefix("canvas ")
        .and_then(|rest| rest.split_once(';'));
    let element = Element::create(document, if canvas.is_some() { "canvas" } else { "div" });
    let element = element.unwrap();
    if let Some((size, rest)) = canvas {
        let (width, height) = size.split_once('x').unwrap();
        element.set_attribute("width", width).unwrap();
        element.set_attribute("height", height).unwrap();
        declarations = rest;
    }
    for declaration in declarations.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            assert!(declaration.trim().is_empty(), "{declaration}");
            continue;
        };
        element
            .set_style(name.trim(), value.trim())
            .unwrap_or_else(|error| panic!("{declaration}: {error:?}"));
    }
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

/// The cases of an oracle whose boxes are not Chromium's. `GRID_CASE` selects
/// and prints cases.
fn different(oracle: &str) -> Vec<String> {
    let oracle: Value = serde_json::from_str(oracle).unwrap();
    let only = std::env::var("GRID_CASE").ok();
    // Another recording of the capture scripts, to look at new cases.
    let other = std::env::var("GRID_ORACLE").map(|path| std::fs::read_to_string(path).unwrap());
    let oracle = match &other {
        Ok(other) => serde_json::from_str(other).unwrap(),
        Err(_) => oracle,
    };
    let mut different = Vec::new();
    for (name, case) in oracle["cases"].as_object().unwrap() {
        if only
            .as_ref()
            .is_some_and(|only| !name.starts_with(only.as_str()))
        {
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
        different.push(name.clone());
    }
    println!("different: {} {}", different.len(), different.join(" "));
    different
}

#[test]
fn grids_match_chromium() {
    let different = different(GRIDS);
    if std::env::var_os("GRID_CASE").is_none() {
        assert_eq!(different, BEYOND_THE_LINE_LIMIT, "the cases that differ");
    }
}

/// `justify-self` and `align-self` between two insets, in blocks, flex
/// containers and grids (the `positioned-alignment-v1` fixture).
#[test]
fn positioned_boxes_align_like_chromium() {
    assert!(different(POSITIONED).is_empty());
}

/// Items with an aspect ratio, canvases and items that hold one, in rows and
/// columns of fixed and automatic size (the `grid-ratio-v1` fixture).
#[test]
fn items_with_a_ratio_match_chromium() {
    assert!(different(RATIOS).is_empty());
}

/// Columns of grids that are as wide as their content (the
/// `grid-intrinsic-v1` fixture).
#[test]
fn intrinsic_columns_match_chromium() {
    assert!(different(INTRINSIC).is_empty());
}

/// Items and canvases whose sizes come from content (the
/// `content-sized-items-v1` fixture). `div-gaps.json` names what differs.
#[test]
fn content_sized_items_match_chromium() {
    let gaps: std::collections::BTreeMap<String, String> =
        serde_json::from_str(CONTENT_GAPS).unwrap();
    let different: std::collections::BTreeSet<String> = different(CONTENT).into_iter().collect();
    if std::env::var_os("GRID_CASE").is_none() {
        assert_eq!(
            different,
            gaps.into_keys().collect(),
            "the cases that differ"
        );
    }
}
