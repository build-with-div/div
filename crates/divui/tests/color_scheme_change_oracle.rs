//! A page follows the system from light to dark and back while it is open, as
//! pinned Chromium 147 recorded it
//! (`tools/qualification/capture_color_scheme_change_oracle.py`).

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::typed_style::Color;
use div::{ColorScheme, Document, Element, StylePreset, StyleSheet};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/color-scheme-change-v1/chromium-linux.json");

/// The colors of one element: `color`, `background-color`, `border-top-color`.
type Colors = [Color; 3];

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

/// The face of a light button in the capture, made on Linux.
const BUTTON_FACE: &str = "rgb(239, 239, 239)";
/// The same in Chromium on Windows, as `ua-defaults-v1` recorded it.
const WINDOWS_BUTTON_FACE: &str = "rgb(240, 240, 240)";

/// `rgb(1, 2, 3)` or `rgba(0, 0, 0, 0)`, as computed values are written.
fn color(text: &str) -> Color {
    let numbers: Vec<u8> = text
        .trim_start_matches("rgba(")
        .trim_start_matches("rgb(")
        .trim_end_matches(')')
        .split(", ")
        .map(|number| number.parse().unwrap())
        .collect();
    match numbers[..] {
        [r, g, b] => Color::from_rgba8(r, g, b, 255),
        [0, 0, 0, 0] => Color::TRANSPARENT,
        _ => panic!("another form of color: {text}"),
    }
}

fn scheme(name: &str) -> ColorScheme {
    match name {
        "light" => ColorScheme::Light,
        "dark" => ColorScheme::Dark,
        _ => panic!("{name}"),
    }
}

fn append(document: &Document, parent: &Element, tag: &str, id: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("id", id).unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// The capture's page: the same elements, each with its id.
fn page(root_scheme: &str, style: &str) -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .document_element()
        .set_style("color-scheme", root_scheme)
        .unwrap();
    let (sheet, report) = StyleSheet::from_css(style);
    assert!(report.is_empty(), "{report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    let body = document.body();
    append(&document, &body, "p", "inherits");
    append(
        &document,
        &append(&document, &body, "p", "direct"),
        "b",
        "child",
    );
    append(&document, &body, "p", "line");
    append(&document, &body, "p", "system");
    for name in ["light", "dark", "both"] {
        let parent = append(&document, &body, "div", name);
        append(&document, &parent, "p", &format!("in-{name}"));
        append(&document, &parent, "button", &format!("{name}-button"));
        if name == "both" {
            append(&document, &parent, "input", "field");
        }
    }
    append(&document, &body, "p", "fixed");
    append(&document, &body, "button", "button");
    let link = append(&document, &body, "a", "link");
    link.set_attribute("href", "#x").unwrap();
    document
}

fn colors(document: &Document, id: &str) -> Colors {
    let element = match id {
        "body" => document.body(),
        id => document.element_by_id(id).unwrap().expect(id),
    };
    let style = element.computed_style().unwrap();
    [
        style.color,
        style.background_color,
        style.border_top_color.resolve(&style.color),
    ]
}

/// Every difference from the recorded page after each change, with the
/// change made while the page is open or before it is built.
fn differences(live: bool) -> Vec<String> {
    let oracle = oracle();
    let style = oracle["style"].as_str().unwrap();
    let mut differences = Vec::new();
    for (root_scheme, states) in oracle["pages"].as_object().unwrap() {
        let mut document = page(root_scheme, style);
        document.update_all().unwrap();
        for (step, state) in states.as_array().unwrap().iter().enumerate() {
            let preferred = state[0].as_str().unwrap();
            if !live {
                document = page(root_scheme, style);
            }
            document.set_color_scheme(scheme(preferred)).unwrap();
            document.update_all().unwrap();
            for (id, expected) in state[1].as_object().unwrap() {
                let expected: Vec<Color> = expected
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|text| match text.as_str().unwrap() {
                        BUTTON_FACE if cfg!(windows) => color(WINDOWS_BUTTON_FACE),
                        text => color(text),
                    })
                    .collect();
                let actual = colors(&document, id);
                if actual[..] != expected[..] {
                    differences.push(format!(
                        "{root_scheme}, step {step} ({preferred}), {id}: {actual:?}, not {expected:?}"
                    ));
                }
            }
        }
    }
    differences
}

#[test]
fn an_open_page_follows_the_system_as_in_chromium() {
    let differences = differences(true);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn a_page_opened_in_either_scheme_looks_as_in_chromium() {
    let differences = differences(false);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
