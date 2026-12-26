//! `text-size-adjust` changes no size on a desktop page, as in pinned
//! Chromium 147.
//!
//! Oracle: `tests/fidelity/fixtures/text-size-adjust-v1/chromium-linux.json`,
//! captured by `tools/qualification/capture_text_size_adjust_oracle.py` on a
//! 400x300 desktop page, with and without `<meta name=viewport>`. Each case
//! sets one value of `text-size-adjust` or `-webkit-text-size-adjust` on an
//! element with `font-size: 16px`, which has a child with `font-size: 1.5em`.
//!
//! In Chromium every case keeps the sizes of the case without a declaration:
//! the font sizes, the line height, the width of a text run and the size of
//! a `10em` box. Div gives both elements Chromium's computed font size, also
//! in the font description it shapes with
//! (`FontDescription::from_computed_style`).

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_text::FontDescription;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-size-adjust-v1/chromium-linux.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).expect("oracle JSON")
}

fn px(value: &Value) -> f32 {
    let text = value.as_str().expect("a computed length");
    text.strip_suffix("px")
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("not a length in px: {text}"))
}

/// The page of one case: `#t` with the case's declaration and `#child`.
fn page(declaration: &str) -> (Engine, NodeHandle, NodeHandle) {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    let t = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(engine.root(), t).unwrap();
    engine
        .set_attribute(
            t,
            "style",
            format!("font-size: 16px; line-height: 1.5; {declaration}"),
        )
        .unwrap();
    let child = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(t, child).unwrap();
    engine
        .set_attribute(child, "style", "font-size: 1.5em")
        .unwrap();
    engine.update().unwrap();
    (engine, t, child)
}

#[test]
fn every_value_keeps_the_sizes_of_the_page_without_it() {
    let oracle = oracle();
    let results = oracle["results"].as_object().expect("results");
    assert_eq!(results.len(), 2, "two pages");
    for (page_name, cases) in results {
        let cases = cases.as_object().expect("cases");
        assert_eq!(cases.len(), 17, "{page_name}: the cases");
        let reference = &cases["no_declaration"];
        for (case, result) in cases {
            for key in ["run_width", "em_box"] {
                assert_eq!(result[key], reference[key], "{page_name} {case}: {key}");
            }
            for element in ["t", "child"] {
                for key in ["font_size", "line_height"] {
                    assert_eq!(
                        result[element][key], reference[element][key],
                        "{page_name} {case}: {element} {key}"
                    );
                }
            }
        }
    }
}

#[test]
fn div_gives_the_font_sizes_chromium_computes() {
    let oracle = oracle();
    let declarations = oracle["cases"].as_object().expect("cases");
    let mut checked = 0;
    for (page_name, cases) in oracle["results"].as_object().expect("results") {
        for (case, result) in cases.as_object().expect("cases") {
            let declaration = declarations[case].as_str().expect("a declaration");
            let (engine, t, child) = page(declaration);
            for (element, node) in [("t", t), ("child", child)] {
                let expected = px(&result[element]["font_size"]);
                let style = engine.computed_style(node).unwrap();
                assert_eq!(
                    style.font_size, expected,
                    "{page_name} {case}: {element} computed font-size"
                );
                assert_eq!(
                    FontDescription::from_computed_style(style).size,
                    expected,
                    "{page_name} {case}: {element} font description"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 2 * 17 * 2);
}
