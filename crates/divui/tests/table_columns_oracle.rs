//! The table-columns-v1 oracle: tables, their rows, cells and contents are
//! where pinned Chromium 147 puts them, for column widths from lengths,
//! percentages, contents, `<col>`s, spans and both table layouts. The
//! table-empty-columns-v1 and table-collapsed-columns-v1 oracles: so are those
//! with more columns than cells. The percent-images-v1 oracle: so are replaced
//! boxes with percentage sizes and the boxes that take their size from them.
//!
//! `tools/qualification/capture_everyday_css_boxes_oracle.py --fixtures NAME`
//! recorded the rectangles. The gaps name the cases that differ; a test fails
//! when its list is out of date in either direction.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::{BTreeMap, BTreeSet};

use div::{Document, Element};

const FIXTURES: &str = "../../tests/fidelity/fixtures";

const TABLE_GAPS: &[(&str, &str)] = &[(
    "flex-column-start-percent",
    "the cross size of a table in a column flexbox leaves out its percentages",
)];

const IMAGE_GAPS: &[(&str, &str)] = &[(
    "grid-item-minimum-percent",
    "a percentage minimum of an image doesn't shrink it in its grid area",
)];

const NO_CELLS: &str = "a fixed table with columns and no cell keeps its size and borders";
const IN_A_GROUP: &str = "an empty column in a group has its empty box at the group's start";
const BETWEEN: &str = "an empty column between others is not as tall as the table";

const COLLAPSED_GAPS: &[(&str, &str)] = &[
    ("no-cells-fixed", NO_CELLS),
    ("group-in-and-out-bare", IN_A_GROUP),
    ("group-in-and-out-fixed-auto", IN_A_GROUP),
    ("group-in-and-out-framed", IN_A_GROUP),
    ("group-in-and-out-rtl", IN_A_GROUP),
    ("group-in-and-out-vertical", IN_A_GROUP),
    ("group-in-and-out-wide", IN_A_GROUP),
    ("second-group-in-and-out-bare", IN_A_GROUP),
    ("second-group-in-and-out-fixed-auto", IN_A_GROUP),
    ("second-group-in-and-out-framed", IN_A_GROUP),
    ("second-group-in-and-out-rtl", IN_A_GROUP),
    ("second-group-in-and-out-vertical", IN_A_GROUP),
    ("second-group-in-and-out-wide", IN_A_GROUP),
    (
        "wide-beyond-bare",
        "the table is 1px wider for a border at its last column's end",
    ),
    ("wide-beyond-fixed-auto", BETWEEN),
    ("wide-beyond-framed", BETWEEN),
    ("wide-beyond-rtl", BETWEEN),
    ("wide-beyond-wide", BETWEEN),
];

fn read(fixture: &str, name: &str) -> serde_json::Value {
    let path = std::path::Path::new(FIXTURES).join(fixture).join(name);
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
    for child in node[2].as_array().unwrap() {
        build(document, &element, child, all);
    }
    parent.append_child(&element).unwrap();
}

/// The boxes that Div puts elsewhere than Chromium.
fn differences(case: &serde_json::Value, expected: &serde_json::Value) -> Vec<String> {
    let document = Document::new(640, 360).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let mut all = Vec::new();
    for node in case["tree"].as_array().unwrap() {
        build(&document, &body, node, &mut all);
    }
    let boxes = expected["boxes"].as_array().unwrap();
    assert_eq!(all.len(), boxes.len());
    let mut wrong = Vec::new();
    for (index, (element, expected)) in all.iter().zip(boxes).enumerate() {
        let chromium: [f32; 4] = serde_json::from_value(expected["rect"].clone()).unwrap();
        let div = element
            .bounding_rect()
            .unwrap()
            .map_or([0.0; 4], |rect| [rect.x, rect.y, rect.width, rect.height]);
        if div != chromium {
            let style = element.get_attribute("style").unwrap().unwrap_or_default();
            wrong.push(format!(
                "{index} ({style}): Chromium at {chromium:?}, Div at {div:?}"
            ));
        }
    }
    wrong
}

fn compare(fixture: &str, gaps: &[(&str, &str)]) {
    let cases = read(fixture, "cases.json");
    let oracle = read(fixture, "chromium-linux.json");
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let gaps: BTreeMap<_, _> = gaps.iter().copied().collect();
    let mut different = BTreeSet::new();
    let mut unexplained = Vec::new();
    for (name, case) in cases.as_object().unwrap() {
        let wrong = differences(case, &oracle["results"][name]);
        if wrong.is_empty() {
            continue;
        }
        if !gaps.contains_key(name.as_str()) {
            unexplained.push(format!("{name}\n  {}", wrong.join("\n  ")));
        }
        different.insert(name.as_str());
    }
    let stale: Vec<_> = gaps
        .keys()
        .filter(|name| !different.contains(*name))
        .collect();
    assert!(
        unexplained.is_empty() && stale.is_empty(),
        "{} differ:\n{}\nmatch now: {stale:?}",
        unexplained.len(),
        unexplained.join("\n")
    );
}

#[test]
fn columns_are_as_wide_as_in_chromium() {
    compare("table-columns-v1", TABLE_GAPS);
}

#[test]
fn percentage_images_are_as_wide_as_in_chromium() {
    compare("percent-images-v1", IMAGE_GAPS);
}

#[test]
fn columns_that_no_cell_starts_in_are_as_wide_as_in_chromium() {
    compare("table-empty-columns-v1", &[]);
}

#[test]
fn collapsed_borders_leave_out_columns_as_chromium_does() {
    compare("table-collapsed-columns-v1", COLLAPSED_GAPS);
}
