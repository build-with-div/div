//! The sheet-semicolons-v1 oracle: what a stray `;` and a string that breaks
//! off leave of a style sheet. Each case is a sheet that gives the elements
//! `a` to `d` a width of their own, and pinned Chromium 147 says which of
//! them have it.

use div::{Document, Element};
use div_style::stylesheet::StyleSheet;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fidelity/fixtures/sheet-semicolons-v1/"
);

fn read(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(format!("{FIXTURE}{name}")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The widths of the elements under `sheet`.
fn widths(sheet: &StyleSheet, tree: &serde_json::Value) -> Vec<f32> {
    let document = Document::new(640, 360).unwrap();
    document.adopt_stylesheet(sheet).unwrap();
    let build = |parent: &Element, node: &serde_json::Value| {
        let element = Element::create(&document, node[0].as_str().unwrap()).unwrap();
        for (name, value) in node[1].as_object().unwrap() {
            let value = value.as_str().unwrap();
            element.set_attribute(name, value).unwrap();
        }
        parent.append_child(&element).unwrap();
        element
    };
    let parent = build(&document.body(), &tree[0]);
    let children = tree[0][2].as_array().unwrap();
    let elements: Vec<_> = children.iter().map(|node| build(&parent, node)).collect();
    document.begin_frame(16.0).unwrap();
    elements
        .iter()
        .map(|element| element.bounding_rect().unwrap().unwrap().width)
        .collect()
}

#[test]
fn rules_apply_as_in_chromium_and_the_strict_reader_accepts_only_whole_sheets() {
    let cases = read("cases.json");
    let oracle = read("chromium-linux.json");
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    for (name, case) in cases.as_object().unwrap() {
        let boxes = oracle["results"][name]["boxes"].as_array().unwrap();
        let chromium: Vec<_> = boxes[1..]
            .iter()
            .map(|one| one["rect"][2].as_f64().unwrap() as f32)
            .collect();
        let text = case["sheet"].as_str().unwrap();
        let (sheet, report) = StyleSheet::from_css(text);
        assert_eq!(widths(&sheet, &case["tree"]), chromium, "{name}");
        let whole = chromium == [10.0, 20.0, 30.0, 40.0];
        assert!(
            whole || !report.is_empty(),
            "{name}: a rule is lost silently"
        );
        match StyleSheet::parse(text) {
            Ok(sheet) => {
                assert!(whole && report.is_empty(), "{name}: {report}");
                assert_eq!(widths(&sheet, &case["tree"]), chromium, "{name}");
            }
            Err(errors) => assert!(!report.is_empty(), "{name}: {errors}"),
        }
    }
}
