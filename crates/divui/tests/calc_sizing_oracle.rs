//! `calc()` in `width`, `height`, `min-*` and `max-*` against pinned Chromium
//! 147 (Tier 0 item 0.2).
//!
//! `tools/qualification/capture_calc_sizing_oracle.py` recorded, in the pinned
//! Windows Chrome-for-Testing at device scale 1, how Chromium reads each value
//! on each sizing property in sixteen layout contexts, and the used size of the
//! target and of its parent. This test builds the same boxes from the same
//! declarations, through Div's literal parser, and requires the same
//! acceptance and the same four sizes, exactly, except for the gaps named
//! below.
//!
//! The `ch`, `ex` and `lh` units read the selected font's metrics. The fixture
//! was measured with Windows' Arial, so those values are compared on Windows.

use div::prelude::*;
use div::typed_style::{parse_literal, AspectRatio, RendererStyleValue, StyleValue};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/calc-sizing-v1/chromium-windows.json");
const DIALOG_ORACLE: &str = include_str!(
    "../../../tests/fidelity/fixtures/calc-sizing-v1/dialog-negative-max-chromium-windows.json"
);

// Cases that differ from Chromium: (context, property, value, what differs).
const GAPS: &[(&str, &str, &str, &str)] = &[
    // A percentage height on a grid item in an auto row: Chromium sizes the
    // row from the item's content, then resolves the percentage against it.
    // Div leaves the row at 0. Plain `50%` differs the same way (div-layout,
    // grid).
    (
        "grid-indefinite",
        "height",
        "50%",
        "height 0 (Chromium 6.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(50%)",
        "height 0 (Chromium 6.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(100% / 3)",
        "height 0 (Chromium 4.328125); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(100% - 6px - 2em)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(50% + 10px)",
        "height 10 (Chromium 16.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(50% - 10px)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(10px + 50%)",
        "height 10 (Chromium 16.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(33.3333% + 0.5px)",
        "height 0.5 (Chromium 4.828125); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(100% / 3 + 1px)",
        "height 1 (Chromium 5.328125); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc((100% - 10px) / 3)",
        "height 0 (Chromium 0.984375); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(2 * (25% + 3px))",
        "height 6 (Chromium 12.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(12.5px + 12.5%)",
        "height 12.5 (Chromium 14.125); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(0% + 40px)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(40px + 0%)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(0px + 25%)",
        "height 0 (Chromium 3.25); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(10% + 1em)",
        "height 16 (Chromium 17.296875); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(-10%)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(10% - 500px)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "calc(100% - 1000px)",
        "parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "-webkit-calc(50% - 1px)",
        "height 0 (Chromium 5.5); parent height 0 (Chromium 13)",
    ),
    (
        "grid-indefinite",
        "height",
        "CALC(50% + 1px)",
        "height 1 (Chromium 7.5); parent height 0 (Chromium 13)",
    ),
    // A zero `max-width` on the child of a shrink-to-fit box: Chromium's
    // parent shrinks to 0, Div's keeps the child's preferred 250px. Plain
    // `0px` differs the same way (div-layout, intrinsic sizing).
    (
        "shrink",
        "max-width",
        "0px",
        "parent width 250 (Chromium 0)",
    ),
    (
        "shrink",
        "max-width",
        "calc(-10px)",
        "parent width 250 (Chromium 0)",
    ),
    (
        "shrink",
        "max-width",
        "calc(1px * -infinity)",
        "parent width 250 (Chromium 0)",
    ),
    (
        "shrink",
        "max-width",
        "calc(1px * NaN)",
        "parent width 250 (Chromium 0)",
    ),
    // An infinite size on a table cell (div-layout, table).
    (
        "table-cell",
        "width",
        "calc(1px * infinity)",
        "width 33554428 (Chromium 300); parent width 33554428 (Chromium 300)",
    ),
    (
        "table-cell",
        "width",
        "calc(1px / 0)",
        "width 33554428 (Chromium 300); parent width 33554428 (Chromium 300)",
    ),
    (
        "table-cell",
        "min-width",
        "calc(1px * infinity)",
        "width 300 (Chromium 33554428); parent width 300 (Chromium 33554428)",
    ),
    (
        "table-cell",
        "min-width",
        "calc(1px / 0)",
        "width 300 (Chromium 33554428); parent width 300 (Chromium 33554428)",
    ),
    (
        "table-cell",
        "min-height",
        "calc(1px * infinity)",
        "height 33554428 (Chromium 200); parent height 33554428 (Chromium 200)",
    ),
    (
        "table-cell",
        "min-height",
        "calc(1px / 0)",
        "height 33554428 (Chromium 200); parent height 33554428 (Chromium 200)",
    ),
    // A percentage height on a flex item with an aspect ratio in a row of
    // indefinite height: Chromium's item is 17 by 8.5, Div's 26 by 13. Plain
    // `50%` differs the same way (div-layout, flex).
    (
        "aspect-flex",
        "height",
        "50%",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(50%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(100% / 3)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(100% - 6px - 2em)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(50% + 10px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(50% - 10px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(10px + 50%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(33.3333% + 0.5px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(100% / 3 + 1px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc((100% - 10px) / 3)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(2 * (25% + 3px))",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(12.5px + 12.5%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(0% + 40px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(40px + 0%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(0px + 25%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(10% + 1em)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(-10%)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(10% - 500px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "calc(100% - 1000px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "-webkit-calc(50% - 1px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    (
        "aspect-flex",
        "height",
        "CALC(50% + 1px)",
        "width 26 (Chromium 17); height 13 (Chromium 8.5); parent height 13 (Chromium 8.5)",
    ),
    // A small width, minimum or maximum on a flex item with an aspect ratio
    // in a row: Chromium keeps the content's 17 by 13 where Div follows the
    // ratio. Plain `3.3px` or `0px` differs the same way (div-layout, flex:
    // flex automatic minimum size with aspect-ratio, engine follow-up PR).
    // The `ch`, `ex` and `lh` rows are compared only on Windows.
    (
        "aspect-flex",
        "width",
        "3.3px",
        "height 1.640625 (Chromium 13); parent height 1.640625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1px / 3)",
        "height 0.15625 (Chromium 13); parent height 0.15625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1px * 3.3)",
        "height 1.640625 (Chromium 13); parent height 1.640625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1in / 7)",
        "height 6.84375 (Chromium 13); parent height 6.84375 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1em + 2px)",
        "height 9 (Chromium 13); parent height 9 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1ch + 1ex)",
        "height 8.59375 (Chromium 13); parent height 8.59375 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "width",
        "calc(1lh + 1px)",
        "height 9.5 (Chromium 13); parent height 9.5 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "0px",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "3.3px",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1px / 3)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1px * 3.3)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1in / 7)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1em + 2px)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1ch + 1ex)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1lh + 1px)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(-10px)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(-10%)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(10% - 500px)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(100% - 1000px)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1px * -infinity)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "min-width",
        "calc(1px * NaN)",
        "height 10 (Chromium 13); parent height 10 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "3.3px",
        "height 1.640625 (Chromium 13); parent height 1.640625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1px / 3)",
        "height 0.15625 (Chromium 13); parent height 0.15625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1px * 3.3)",
        "height 1.640625 (Chromium 13); parent height 1.640625 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1in / 7)",
        "height 6.84375 (Chromium 13); parent height 6.84375 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1em + 2px)",
        "height 9 (Chromium 13); parent height 9 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1ch + 1ex)",
        "height 8.59375 (Chromium 13); parent height 8.59375 (Chromium 13)",
    ),
    (
        "aspect-flex",
        "max-width",
        "calc(1lh + 1px)",
        "height 9.5 (Chromium 13); parent height 9.5 (Chromium 13)",
    ),
    ("aspect-flex", "max-height", "0px", "width 0 (Chromium 17)"),
    (
        "aspect-flex",
        "max-height",
        "3.3px",
        "width 6.59375 (Chromium 17)",
    ),
    (
        "aspect-flex",
        "max-height",
        "calc(1px / 3)",
        "width 0.65625 (Chromium 17)",
    ),
    (
        "aspect-flex",
        "max-height",
        "calc(1px * 3.3)",
        "width 6.59375 (Chromium 17)",
    ),
    (
        "aspect-flex",
        "max-height",
        "calc(-10px)",
        "width 0 (Chromium 17)",
    ),
    (
        "aspect-flex",
        "max-height",
        "calc(1px * -infinity)",
        "width 0 (Chromium 17)",
    ),
    (
        "aspect-flex",
        "max-height",
        "calc(1px * NaN)",
        "width 0 (Chromium 17)",
    ),
    // A small `max-width` on a flex item with an aspect ratio in a column:
    // Chromium's column takes the height from the ratio, Div's keeps the
    // content's 13px. Plain `3.3px` or `0px` differs the same way
    // (div-layout, flex: flex automatic minimum size with aspect-ratio,
    // engine follow-up PR). The `ch`, `ex` and `lh` rows are compared only
    // on Windows.
    (
        "aspect-flex-column",
        "max-width",
        "0px",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "3.3px",
        "parent height 13 (Chromium 1.640625)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1px / 3)",
        "parent height 13 (Chromium 0.15625)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1px * 3.3)",
        "parent height 13 (Chromium 1.640625)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1in / 7)",
        "parent height 13 (Chromium 6.84375)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1em + 2px)",
        "parent height 13 (Chromium 9)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1ch + 1ex)",
        "parent height 13 (Chromium 8.59375)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1lh + 1px)",
        "parent height 13 (Chromium 9.5)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(-10px)",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(-10%)",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(10% - 500px)",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(100% - 1000px)",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1px * -infinity)",
        "parent height 13 (Chromium 0)",
    ),
    (
        "aspect-flex-column",
        "max-width",
        "calc(1px * NaN)",
        "parent height 13 (Chromium 0)",
    ),
];

fn set(element: &Element, name: &str, literal: &str) {
    // Div's parser has no `aspect-ratio` literal, so the contexts' one ratio
    // is set as its typed value.
    if name == "aspect-ratio" {
        assert_eq!(literal, "2 / 1");
        let ratio = AspectRatio {
            ratio: (2.0, 1.0),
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

fn set_all(element: &Element, declarations: &Value) {
    for (name, value) in declarations.as_object().unwrap() {
        set(element, name, value.as_str().unwrap());
    }
}

fn font_dependent(value: &str) -> bool {
    ["ch", "ex", "lh"]
        .iter()
        .any(|unit| value.contains(&format!("1{unit}")))
}

#[test]
fn calc_sizes_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let cases: Vec<&Value> = oracle["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| cfg!(windows) || !font_dependent(case[2].as_str().unwrap()))
        .collect();
    let document = Document::new(800, 600).unwrap();
    let body = document.body();
    set(&body, "margin", "0px");
    set(&body, "font-family", "Arial");
    set(&body, "font-size", "16px");
    let mut boxes = Vec::with_capacity(cases.len());
    for case in &cases {
        let (context, name, value) = (
            case[0].as_str().unwrap(),
            case[1].as_str().unwrap(),
            case[2].as_str().unwrap(),
        );
        let spec = &oracle["contexts"][context];
        let wrapper = Element::create(&document, "div").unwrap();
        set(&wrapper, "position", "absolute");
        set(&wrapper, "left", "0px");
        set(&wrapper, "top", "0px");
        set(&wrapper, "width", "800px");
        set(&wrapper, "height", "400px");
        set(&wrapper, "overflow", "hidden");
        body.append_child(&wrapper).unwrap();
        let parent = Element::create(&document, "div").unwrap();
        set_all(&parent, &spec["parent"]);
        wrapper.append_child(&parent).unwrap();
        let target = Element::create(&document, "div").unwrap();
        set_all(&target, &spec["target"]);
        if let Some(base) = oracle["base"].get(name) {
            set(
                &target,
                base[0].as_str().unwrap(),
                base[1].as_str().unwrap(),
            );
        }
        let property = StyleProperty::from_css_name(name).unwrap();
        let accepted = parse_literal(property, value).ok();
        if let Some(parsed) = &accepted {
            target.set_property(property, parsed.clone()).unwrap();
        }
        parent.append_child(&target).unwrap();
        let inner = Element::create(&document, "div").unwrap();
        set(&inner, "width", "17px");
        set(&inner, "height", "13px");
        target.append_child(&inner).unwrap();
        boxes.push((accepted.is_some(), target, parent));
    }
    let mut differences = Vec::new();
    for (case, (accepted, target, parent)) in cases.iter().zip(&boxes) {
        let kept = !case[3].as_str().unwrap().is_empty();
        let mut what = Vec::new();
        if *accepted != kept {
            what.push(format!("Div accepted {accepted}, Chromium kept {kept}"));
        }
        let own = target.bounding_rect().unwrap().unwrap();
        let outer = parent.bounding_rect().unwrap().unwrap();
        for (label, actual, column) in [
            ("width", own.width, 5),
            ("height", own.height, 6),
            ("parent width", outer.width, 7),
            ("parent height", outer.height, 8),
        ] {
            let expected = case[column].as_f64().unwrap();
            if actual as f64 != expected {
                what.push(format!("{label} {actual} (Chromium {expected})"));
            }
        }
        if !what.is_empty() {
            differences.push((
                case[0].as_str().unwrap(),
                case[1].as_str().unwrap(),
                case[2].as_str().unwrap(),
                what.join("; "),
            ));
        }
    }
    let unexpected: Vec<_> = differences
        .iter()
        .filter(|(context, name, value, what)| {
            !GAPS
                .iter()
                .any(|gap| gap.0 == *context && gap.1 == *name && gap.2 == *value && gap.3 == what)
        })
        .collect();
    // Only Windows compares the font-dependent cases, so only it expects their gaps.
    let fixed: Vec<_> = GAPS
        .iter()
        .filter(|gap| cfg!(windows) || !font_dependent(gap.2))
        .filter(|gap| {
            !differences.iter().any(|(context, name, value, what)| {
                gap.0 == *context && gap.1 == *name && gap.2 == *value && gap.3 == what
            })
        })
        .collect();
    if let Ok(path) = std::env::var("CALC_SIZING_DIFF") {
        let text: String = differences
            .iter()
            .map(|(context, name, value, what)| format!("{context}\t{name}\t{value}\t{what}\n"))
            .collect();
        std::fs::write(path, text).unwrap();
    }
    assert!(
        unexpected.is_empty() && fixed.is_empty(),
        "{} of {} cases differ from Chromium.\nUnexpected: {:#?}\nGaps that no longer differ: {fixed:#?}",
        differences.len(),
        cases.len(),
        &unexpected[..unexpected.len().min(40)],
    );
}

#[test]
fn calc_sizes_follow_the_font_and_the_viewport() {
    let document = Document::new(800, 600).unwrap();
    let body = document.body();
    set(&body, "margin", "0px");
    let element = Element::create(&document, "div").unwrap();
    set(&element, "font-size", "16px");
    set(&element, "width", "calc(50vw + 1em)");
    set(&element, "height", "calc(10vh + 2em)");
    body.append_child(&element).unwrap();
    let size = || {
        let rect = element.bounding_rect().unwrap().unwrap();
        (rect.width, rect.height)
    };
    assert_eq!(size(), (416.0, 92.0));
    set(&element, "font-size", "20px");
    assert_eq!(size(), (420.0, 100.0));
    document
        .set_viewport(ViewportMetrics::from_logical_size(1000.0, 400.0, 1.0).unwrap())
        .unwrap();
    assert_eq!(size(), (520.0, 80.0));
}

/// The modal dialog's `max-width: calc(100% - 6px - 2em)` is negative in a
/// viewport narrower than 38px at a 16px font, and clamps to zero. The fixture
/// holds Chromium's real modal dialog and a fixed box with the same longhands.
#[test]
fn the_dialog_maximum_clamps_a_negative_result_to_zero() {
    let oracle: Value = serde_json::from_str(DIALOG_ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let cases = oracle["cases"].as_array().unwrap();
    let negative = cases
        .iter()
        .filter(|case| case[0].as_f64().unwrap() < 38.0 || case[1].as_f64().unwrap() < 38.0)
        .count();
    assert_eq!(negative, 4);
    for case in cases {
        let number = |column: usize| case[column].as_f64().unwrap();
        assert_eq!(
            (number(2), number(3)),
            (number(4), number(5)),
            "Chromium's dialog and box differ"
        );
        let document = Document::new(number(0) as i32, number(1) as i32).unwrap();
        let body = document.body();
        set(&body, "margin", "0px");
        let element = Element::create(&document, "div").unwrap();
        for (name, value) in oracle["declarations"].as_object().unwrap() {
            // Div's literal for a border width is a whole number of pixels.
            let value = value.as_str().unwrap();
            let border_width = name.starts_with("border-") && name.ends_with("-width");
            let literal = if border_width {
                value.trim_end_matches("px")
            } else {
                value
            };
            set(&element, name, literal);
        }
        body.append_child(&element).unwrap();
        let rect = element.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (rect.width as f64, rect.height as f64),
            (number(4), number(5)),
            "viewport {} by {}",
            number(0),
            number(1)
        );
    }
}
