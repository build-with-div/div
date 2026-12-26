//! The form-controls part of the browser preset's sheet against pinned
//! Chromium 147's default style for the `button` element.
//!
//! `tools/qualification/capture_ua_form_controls_oracle.py` records, for each
//! case in `tests/fidelity/fixtures/ua-form-controls-v1/`, every longhand
//! whose computed value differs from an unknown `x-ref` element beside it,
//! with pinned Linux Chromium, and the box of a rendered copy. This test
//! builds each button under `StylePreset::BROWSER` and checks:
//!
//! - every longhand the part sets equals Chromium's value;
//! - `align-content`, which the HTML Standard's rule sets to `center` but
//!   Chromium leaves at `normal`, stays at `x-ref`'s value;
//! - an empty button's border box is Chromium's size.
//!
//! The capture script launches Chrome through
//! `capture_ua_sheet_oracle.py`'s `LinuxChrome`; the fixture was captured by
//! a frozen kit with both scripts at the hashes the components track file
//! records.
//!
//! The longhands the oracle records and this test does not compare are listed
//! exactly in `NOT_COMPARED`, with the reason, so a change in either fails
//! here.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use div::prelude::*;
use div::typed_style::Length;
use div::{ComputedStyle, StylePreset};

/// The longhands this test compares: the ones the part's rule sets. Each
/// logical longhand Chromium reports is compared as the physical one it
/// maps to in horizontal, left-to-right text.
const MODELLED: &[&str] = &[
    "border-block-end-style",
    "border-block-end-width",
    "border-block-start-style",
    "border-block-start-width",
    "border-bottom-style",
    "border-bottom-width",
    "border-inline-end-style",
    "border-inline-end-width",
    "border-inline-start-style",
    "border-inline-start-width",
    "border-left-style",
    "border-left-width",
    "border-right-style",
    "border-right-width",
    "border-top-style",
    "border-top-width",
    "box-sizing",
    "display",
    "padding-block-end",
    "padding-block-start",
    "padding-bottom",
    "padding-inline-end",
    "padding-inline-start",
    "padding-left",
    "padding-right",
    "padding-top",
    "text-align",
];

/// Longhands Chromium's default style sets on a button that this part does
/// not: the button's native appearance, a named gap until the styled-control
/// rule (RFC 0004, prerequisite 3).
const NOT_COMPARED: &[(&str, &str)] = &[
    (
        "appearance",
        "native appearance: Div has no `appearance` yet",
    ),
    (
        "background-color",
        "native appearance: the button face system colour",
    ),
    ("cursor", "native appearance: the control's cursor"),
    ("font-family", "native appearance: the control font"),
    ("font-size", "native appearance: the control font"),
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/ua-form-controls-v1")
}

fn oracle() -> serde_json::Value {
    let path = fixtures().join("chromium-linux.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

/// `InlineBlock` as `inline-block`: Div's unit variants in CSS spelling.
fn kebab(debug: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for (index, ch) in format!("{debug:?}").chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn length(value: Length) -> String {
    assert!(value.is_fixed(), "{value:?} is not a px length");
    let text = format!("{}", value.value());
    format!("{}px", text.strip_suffix(".0").unwrap_or(&text))
}

/// The physical longhand a logical one maps to in horizontal, left-to-right
/// text.
fn physical(name: &str) -> String {
    name.replace("block-start", "top")
        .replace("block-end", "bottom")
        .replace("inline-start", "left")
        .replace("inline-end", "right")
}

/// Div's computed value of `name`, spelt as `getComputedStyle` spells it.
fn div_value(style: &ComputedStyle, name: &str) -> String {
    let border_width = |width: i32| format!("{width}px");
    match physical(name).as_str() {
        "border-top-style" => kebab(style.border_top_style),
        "border-right-style" => kebab(style.border_right_style),
        "border-bottom-style" => kebab(style.border_bottom_style),
        "border-left-style" => kebab(style.border_left_style),
        "border-top-width" => border_width(style.border_top_width),
        "border-right-width" => border_width(style.border_right_width),
        "border-bottom-width" => border_width(style.border_bottom_width),
        "border-left-width" => border_width(style.border_left_width),
        "box-sizing" => kebab(style.box_sizing),
        "display" => kebab(style.display),
        "padding-top" => length(style.padding_top),
        "padding-right" => length(style.padding_right),
        "padding-bottom" => length(style.padding_bottom),
        "padding-left" => length(style.padding_left),
        "text-align" => kebab(style.text_align),
        other => panic!("no Div value for `{other}`"),
    }
}

fn document() -> Document {
    let document = Document::with_font_collection(
        ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
}

fn button(document: &Document, case: &serde_json::Value) -> Element {
    let element = Element::create(document, case["tag"].as_str().unwrap()).unwrap();
    let attributes: BTreeMap<String, String> =
        serde_json::from_value(case["attributes"].clone()).unwrap();
    for (name, value) in &attributes {
        element.set_attribute(name, value).unwrap();
    }
    let text = case["text"].as_str().unwrap();
    if !text.is_empty() {
        element.create_text_child(text).unwrap();
    }
    document.body().append_child(&element).unwrap();
    element
}

#[test]
fn the_form_controls_part_computes_as_chromium() {
    let oracle = oracle();
    let cases = oracle["cases"].as_object().unwrap();
    let document = document();
    let mut differences = Vec::new();
    let mut not_compared = BTreeSet::new();
    let mut compared = 0;
    for (id, case) in cases {
        let computed: BTreeMap<String, String> =
            serde_json::from_value(case["computed"].clone()).unwrap();
        for name in computed.keys() {
            if !MODELLED.contains(&name.as_str()) {
                not_compared.insert(name.clone());
            }
        }
        let style = button(&document, case).computed_style().unwrap();
        assert!(
            !computed.contains_key("align-content"),
            "{id}: Chromium now sets `align-content`; the sheet leaves it out"
        );
        let reference = Element::create(&document, "x-ref").unwrap();
        document.body().append_child(&reference).unwrap();
        assert_eq!(
            style.align_content,
            reference.computed_style().unwrap().align_content,
            "{id}: align-content"
        );
        for name in MODELLED {
            let expected = computed
                .get(*name)
                .unwrap_or_else(|| panic!("{id}: Chromium sets no `{name}`"));
            let actual = div_value(&style, name);
            compared += 1;
            if *expected != actual {
                differences.push(format!("{id} {name}: Chromium {expected}, Div {actual}"));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "differences:\n{}",
        differences.join("\n")
    );
    let expected_not_compared: BTreeSet<String> = NOT_COMPARED
        .iter()
        .map(|(name, _)| name.to_string())
        .collect();
    assert_eq!(
        not_compared, expected_not_compared,
        "longhands this test does not compare"
    );
    assert_eq!(compared, cases.len() * MODELLED.len());
}

/// An empty button's border box is its padding and border alone: Chromium's
/// rendered copy is 16 by 6 pixels. Buttons with text are not compared,
/// because their font is the native appearance's (`NOT_COMPARED`).
#[test]
fn an_empty_button_has_chromiums_box() {
    let oracle = oracle();
    let document = document();
    for id in ["button-empty", "button-type-button-empty"] {
        let case = &oracle["cases"][id];
        let element = button(&document, case);
        let rect = element.bounding_rect().unwrap().expect("a box");
        let expected = (
            case["box"]["width"].as_f64().unwrap() as f32,
            case["box"]["height"].as_f64().unwrap() as f32,
        );
        assert_eq!((rect.width, rect.height), expected, "{id}");
    }
}
