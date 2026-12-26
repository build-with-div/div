//! How far padded boxes with wide lines scroll, against pinned Chromium 147
//! (`tests/fidelity/fixtures/padded-line-scroll-v1`, written by
//! `tools/qualification/capture_padded_line_scroll_oracle.py`).

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/padded-line-scroll-v1/chromium-linux.json");

/// Not Chrome's yet, with what Div has: a line with a negative indent; text
/// that may not wrap, beside a float that leaves it no room; and the text an
/// ellipsis hides, which counts in Chrome.
const GAPS: [(&str, [f64; 2]); 3] = [
    ("negative-indent", [194.0, 57.0]),
    ("float", [174.0, 57.0]),
    ("ellipsis", [124.0, 72.0]),
];

fn append(document: &Document, parent: &Element, content: &Value) {
    for part in content.as_array().unwrap() {
        if let Some(text) = part.as_str() {
            let text = document.create_text_node(text).unwrap();
            parent.append_node(&text).unwrap();
            continue;
        }
        let element = Element::create(document, part[0].as_str().unwrap()).unwrap();
        element
            .set_attribute("style", part[1].as_str().unwrap())
            .unwrap();
        parent.append_child(&element).unwrap();
        append(document, &element, &part[2]);
    }
}

#[test]
fn padding_follows_the_end_of_lines() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = Document::new(800, 4000).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            ),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let mut wrong = Vec::new();
    for case in oracle["boxes"].as_array().unwrap() {
        let element = Element::create(&document, "div").unwrap();
        let base = oracle["base"].as_str().unwrap();
        let style = format!("{base};{}", case["style"].as_str().unwrap());
        element.set_attribute("style", &style).unwrap();
        document.body().append_child(&element).unwrap();
        append(&document, &element, &case["content"]);
        let (width, height, start): (f64, f64, Option<f64>) =
            serde_json::from_value(case["scroll"].clone()).unwrap();
        let expected = [width, height];
        if let (Some(start), Some(Node::Text(text))) =
            (start, element.child_nodes().unwrap().into_iter().next())
        {
            let rects = text.range_client_rects(0..1).unwrap();
            let left = element.bounding_rect().unwrap().unwrap().x;
            // The first character is at the line's left in either direction.
            let found = f64::from(rects[0].x - left);
            if found != start {
                wrong.push(format!("{} starts at {found}, Chrome {start}", case["box"]));
            }
        }
        let found = [element.scroll_width(), element.scroll_height()]
            .map(|size| f64::from(size.unwrap()));
        if let Some((name, gap)) = GAPS.iter().find(|(name, _)| case["box"] == *name) {
            assert_ne!(*gap, expected);
            assert_eq!(found, *gap, "{name}");
        } else if found != expected {
            wrong.push(format!("{} {found:?}, Chrome {expected:?}", case["box"]));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
