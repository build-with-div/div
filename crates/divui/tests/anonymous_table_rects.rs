//! The boxes of table parts outside a table against pinned Chromium 147
//! (`tests/fidelity/fixtures/anonymous-table-rects-v1`, written by
//! `tools/qualification/capture_anonymous_table_rects_oracle.py`).

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/anonymous-table-rects-v1/chromium-linux.json");

/// The line in these boxes holds only inline blocks that are no higher than
/// its line height. Div keeps it at that height, 16px. In Chrome they stand on
/// the baseline, and the line's own descent is below them.
const GAPS: [&str; 2] = ["rows-in-inline-block", "only-inner-block"];

fn append(document: &Document, parent: &Element, content: &Value, all: &mut Vec<Element>) {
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
        all.push(element.clone());
        append(document, &element, &part[2], all);
    }
}

#[test]
fn table_parts_outside_a_table_have_chromes_boxes() {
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
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for case in oracle["boxes"].as_array().unwrap() {
        let element = Element::create(&document, "div").unwrap();
        let base = oracle["base"].as_str().unwrap();
        let style = format!("{base};{}", case["style"].as_str().unwrap());
        element.set_attribute("style", &style).unwrap();
        body.append_child(&element).unwrap();
        let mut all = vec![element.clone()];
        append(&document, &element, &case["content"], &mut all);
        let expected: Vec<[f64; 4]> = serde_json::from_value(case["rects"].clone()).unwrap();
        assert_eq!(all.len(), expected.len());
        // Each box is measured in its own place, whatever the ones before are.
        let origin = element.bounding_rect().unwrap().unwrap().y;
        for (i, (element, mut expected)) in all.iter().zip(expected.clone()).enumerate() {
            let found = element.bounding_rect().unwrap().map_or([0.0; 4], |rect| {
                [rect.x, rect.y - origin, rect.width, rect.height].map(f64::from)
            });
            if expected != [0.0; 4] {
                expected[1] -= case["rects"][0][1].as_f64().unwrap();
            }
            count += 1;
            if i == 0 && GAPS.contains(&case["box"].as_str().unwrap()) {
                assert_eq!((found[3], expected[3]), (16.0, 21.0), "a closed gap?");
                continue;
            }
            if found != expected {
                wrong.push(format!(
                    "{} {i} {found:?}, Chrome {expected:?}",
                    case["box"]
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {count} differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
