//! How the margins of its children lengthen a scroll box, against pinned
//! Chromium 147 (`tests/fidelity/fixtures/scroll-child-margins-v1`, written
//! by `tools/qualification/capture_scroll_child_margins_oracle.py`).

use div::prelude::*;
use div::testing::TestApp;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/scroll-child-margins-v1/chromium-linux.json");

/// The boxes, writing modes and contents that still differ, nearly all of them
/// for how large or where Div makes the children: in columns, in a flex item
/// with blocks of a vertical writing mode, and in `column-reverse`.
const GAPS: &[[&str; 3]] = &[
    ["column column-reverse", "rtl", "empty-nested"],
    [
        "column column-reverse",
        "rtl vertical-rl vertical-lr",
        "float-in-block",
    ],
    [
        "column column-reverse",
        "vertical-rl vertical-lr",
        "holds-point tall-parent",
    ],
    [
        "column column-reverse flex flex-centred reverse visible-flex wrap wrap-reverse",
        "vertical-rl vertical-lr",
        "nested nested-border",
    ],
    [
        "column flex flex-centred reverse visible-flex wrap wrap-reverse",
        "vertical-rl vertical-lr",
        "end-of-two",
    ],
    [
        "column-reverse",
        "ltr rtl",
        "negative relative-left-below relative-point",
    ],
    [
        "column-reverse",
        "ltr rtl vertical-rl vertical-lr",
        "end-of-two",
    ],
    [
        "columns",
        "ltr rtl vertical-lr",
        "small-start vertical-child",
    ],
    [
        "columns",
        "ltr rtl vertical-rl vertical-lr",
        "contents float-in-block scroller",
    ],
    ["columns", "rtl vertical-rl vertical-lr", "absolute"],
    ["columns", "vertical-rl", "absolute-left-below small"],
    [
        "flex flex-centred reverse wrap wrap-reverse",
        "vertical-rl vertical-lr",
        "empty-nested",
    ],
    [
        "flex flex-centred reverse visible-flex wrap wrap-reverse",
        "vertical-rl vertical-lr",
        "float-in-block",
    ],
    // A box that does not scroll forgets what lies before its start, which a
    // box around it that scrolls the other way can reach.
    ["reverse", "ltr", "holds-left-below"],
    [
        "column-reverse columns wrap-reverse",
        "vertical-lr",
        "holds-left-below",
    ],
];

fn is_gap(name: &str) -> bool {
    let mut parts = name.split('/');
    let parts = [(); 3].map(|()| parts.next().unwrap());
    let holds = |(list, part): (&&str, &str)| list.split(' ').any(|item| item == part);
    GAPS.iter().any(|gap| gap.iter().zip(parts).all(holds))
}

fn build(document: &Document, parent: &Element, style: &Value, children: &Value) -> Element {
    let element = Element::create(document, "div").unwrap();
    let style = style.as_str().unwrap();
    element.set_attribute("style", style).unwrap();
    for child in children.as_array().unwrap() {
        build(document, &element, &child[0], &child[1]);
    }
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn a_box_scrolls_as_far_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(|| view! { <div></div> });
    let document = app.document().clone();
    let cases = oracle["cases"].as_object().unwrap();
    let mut different = Vec::new();
    for (name, case) in cases {
        let element = build(&document, &document.body(), &case[0], &case[1]);
        let mut own = vec![
            f64::from(element.scroll_width().unwrap()),
            f64::from(element.scroll_height().unwrap()),
        ];
        for far in [-1e6, 1e6] {
            element.scroll_to(far, far).unwrap();
            own.push(element.scroll_left().unwrap());
            own.push(element.scroll_top().unwrap());
        }
        element.remove().unwrap();
        let wanted: Vec<f64> = serde_json::from_value(case[2].clone()).unwrap();
        match (own == wanted, is_gap(name)) {
            (false, false) => different.push(format!("{name}: {own:?} Chrome {wanted:?}")),
            (true, true) => different.push(format!("{name} is no gap any more")),
            _ => {}
        }
    }
    let (count, all) = (different.len(), cases.len());
    assert_eq!(all, 6688);
    assert!(
        different.is_empty(),
        "{count} of {all}:\n{}",
        different.join("\n")
    );
}
