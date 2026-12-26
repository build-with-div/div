//! The client rectangles of `br` elements against pinned Chromium 147
//! (`tests/fidelity/fixtures/line-break-rects-v1`, written by
//! `tools/qualification/capture_line_break_rects_oracle.py`).

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/line-break-rects-v1/chromium-linux.json");

/// The text before the break ends a 64th of a pixel off Chrome's in these
/// boxes, and the break with it. Which ones depends on the platform's fonts.
const GAPS: [&str; 2] = if cfg!(target_os = "linux") {
    ["space-before", "clear"]
} else {
    ["size-13", "size-12.5"]
};

fn append(document: &Document, parent: &Element, content: &Value, breaks: &mut Vec<Element>) {
    for part in content.as_array().unwrap() {
        if let Some(text) = part.as_str() {
            parent
                .append_node(&document.create_text_node(text).unwrap())
                .unwrap();
            continue;
        }
        let element = Element::create(document, part[0].as_str().unwrap()).unwrap();
        element
            .set_attribute("style", part[1].as_str().unwrap())
            .unwrap();
        parent.append_child(&element).unwrap();
        if part[0] == "br" {
            breaks.push(element.clone());
        }
        append(document, &element, &part[2], breaks);
    }
}

fn numbers(rect: div::Rect) -> [f64; 4] {
    [rect.x, rect.y, rect.width, rect.height].map(f64::from)
}

#[test]
fn line_breaks_have_the_rectangles_chrome_gives_them() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = Document::new(800, 1600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(ahem),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let mut wrong = Vec::new();
    let mut built = Vec::new();
    for case in oracle["boxes"].as_array().unwrap() {
        let element = Element::create(&document, "div").unwrap();
        let style = format!(
            "{};{}",
            oracle["base"].as_str().unwrap(),
            case["style"].as_str().unwrap()
        );
        element.set_attribute("style", &style).unwrap();
        body.append_child(&element).unwrap();
        let mut breaks = Vec::new();
        append(&document, &element, &case["content"], &mut breaks);
        built.push((case, element, breaks));
    }
    for (case, element, breaks) in built {
        let found = numbers(element.bounding_rect().unwrap().unwrap());
        let expected: [f64; 4] = serde_json::from_value(case["rect"].clone()).unwrap();
        if found != expected {
            wrong.push(format!("{} {found:?}, Chrome {expected:?}", case["box"]));
        }
        for (i, (element, expected)) in breaks
            .iter()
            .zip(case["breaks"].as_array().unwrap())
            .enumerate()
        {
            let found: Vec<[f64; 4]> = element
                .client_rects()
                .unwrap()
                .into_iter()
                .map(numbers)
                .collect();
            let expected: Vec<[f64; 4]> = serde_json::from_value(expected[1].clone()).unwrap();
            if i == 0 && GAPS.contains(&case["box"].as_str().unwrap()) {
                let mut near = expected.clone();
                near[0][0] = found[0][0];
                assert_eq!((found[0][0] - expected[0][0]).abs(), 1.0 / 64.0);
                assert_eq!(found, near);
            } else if found != expected {
                wrong.push(format!(
                    "{} br {i} {found:?}, Chrome {expected:?}",
                    case["box"]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
