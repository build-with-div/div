//! What controls with a percentage width contribute to the min-content width
//! of the box around them (CSS Sizing 3, section 5.2.2), against the frames
//! that Chromium 147 gave: `tests/fidelity/fixtures/compressible-controls-v1`.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element, StylePreset};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/compressible-controls-v1/cases.json");
const CHROMIUM: &str =
    include_str!("../../../tests/fidelity/fixtures/compressible-controls-v1/chromium-linux.json");

/// Cases that are known to differ.
const GAPS: &[&str] = &[];

/// Build a case; the elements in the order of the document.
fn build(doc: &Document, parent: &Element, node: &Value, elements: &mut Vec<Element>) {
    if let Some(text) = node.as_str() {
        parent.set_text(text).unwrap();
        return;
    }
    let element = Element::create(doc, node[0].as_str().unwrap()).unwrap();
    for (name, value) in node[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    parent.append_child(&element).unwrap();
    elements.push(element.clone());
    for child in node[2].as_array().unwrap() {
        build(doc, &element, child, elements);
    }
}

/// The width of the box around the control.
fn wrapper(name: &str) -> usize {
    if name.starts_with("table-") {
        3
    } else {
        1
    }
}

fn check(container: &str) {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let chromium: Value = serde_json::from_str(CHROMIUM).unwrap();
    let expected = |name: &str| {
        chromium["results"][name]["boxes"][wrapper(name)]["rect"][2]
            .as_f64()
            .unwrap() as f32
    };
    let actual = |name: &str| {
        let doc = Document::new(800, 600).unwrap();
        doc.set_style_preset(StylePreset::BROWSER).unwrap();
        let mut elements = Vec::new();
        for node in cases[name]["tree"].as_array().unwrap() {
            build(&doc, &doc.body(), node, &mut elements);
        }
        let bounds = elements[wrapper(name)].bounding_rect().unwrap();
        bounds.unwrap().width
    };
    let mut differ = Vec::new();
    let mut checked = 0;
    for name in cases.as_object().unwrap().keys() {
        let (control, sizing) = name.rsplit_once('-').unwrap();
        if !name.starts_with(container) || sizing == "auto" {
            continue;
        }
        // The natural widths depend on the fonts of the machine.
        let natural = format!("{control}-auto");
        let (ours, wanted) = if expected(name) == expected(&natural) {
            (actual(name), actual(&natural))
        } else {
            (actual(name), expected(name))
        };
        checked += 1;
        if (ours - wanted).abs() > 0.02 {
            differ.push((name.clone(), ours, wanted));
        }
    }
    assert_eq!(checked, 14 * 8);
    let (known, new): (Vec<_>, Vec<_>) = differ
        .into_iter()
        .partition(|(name, ..)| GAPS.contains(&name.as_str()));
    assert!(new.is_empty(), "(case, width, expected): {new:#?}");
    let closed: Vec<_> = GAPS
        .iter()
        .filter(|gap| gap.starts_with(container) && !known.iter().any(|(name, ..)| name == *gap))
        .collect();
    assert!(closed.is_empty(), "no longer differ: {closed:?}");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_grid_items() {
    check("grid");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_flex_items() {
    check("flex");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_auto_table_columns() {
    check("table");
}

#[test]
fn percentage_sized_controls_do_not_hold_open_floats() {
    check("float");
}

#[test]
fn percentage_sized_controls_keep_their_natural_width_where_there_is_room() {
    check("wide");
}
