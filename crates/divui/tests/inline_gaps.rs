//! Text widths and lines beside floats against pinned Chromium 147
//! (`tests/fidelity/fixtures/inline-gaps-v1`, written by
//! `tools/qualification/capture_inline_gaps_oracle.py`, which has the boxes).
//!
//! Every number is compared in layout units, 64ths of a device pixel, the unit
//! in which both engines place boxes: a number of the capture is a 32-bit
//! float in CSS pixels, and one from the bottom of a long page has lost digits
//! far below that unit.

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

/// How many boxes of each page there are, so that none is dropped unnoticed.
const WIDTH_BOXES: usize = 57;
const FLOAT_BOXES: usize = 75;

/// The boxes that still differ, all because Div places the floats of a text
/// before its lines, some at an estimated height:
///
/// - A float in the middle of a word: Chrome moves the whole word to the next
///   line, and this float with it or below it.
/// - A line before a float of its own text sees the earlier floats of that text
///   at its top only, not the ones that start beside its lower part.
/// - A float with a negative margin takes its whole width from the line that
///   it is in, not the width of its margin box.
///
/// And text that doesn't wrap, right after a letter: Chrome moves the word with
/// it when it doesn't fit, Div lets it overflow.
const FLOAT_GAPS: [&str; 5] = [
    "20@1 earlier-float-in-same-text",
    "20@1 float-after-wide-line",
    "20@1 float-in-word",
    "20@1 float-with-negative-margin",
    "20@1 word-over-normal-then-nowrap",
];

/// An advance of 36.000004px that ends a long text: Div takes it as the
/// difference of two 32-bit positions, 36px, a layout unit less than Chrome.
const WIDTH_GAPS: [&str; 2] = ["24@1.5 hyphen-narrow", "24@1.5 wrapped-anywhere"];

fn append(document: &Document, parent: &Element, content: &Value, all: &mut Vec<Element>) {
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
        all.push(element.clone());
        append(document, &element, &part[2], all);
    }
}

fn document(scale: f64) -> Document {
    let viewport = ViewportMetrics::from_logical_size(1600.0, 900.0, scale).unwrap();
    let document = Document::with_viewport_metrics(viewport).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            ),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    // Without the scroll bar of a page that is taller than the window.
    document
        .body()
        .set_attribute("style", "margin:0;overflow:hidden")
        .unwrap();
    document
}

/// `rect` in layout units, from the top left corner of `origin`.
fn units(rect: [f64; 4], origin: [f64; 2], scale: f64) -> [i64; 4] {
    [rect[0] - origin[0], rect[1] - origin[1], rect[2], rect[3]]
        .map(|value| (value * scale * 64.0).round() as i64)
}

fn rect(element: &Element) -> [f64; 4] {
    element.bounding_rect().unwrap().map_or([0.0; 4], |rect| {
        [rect.x, rect.y, rect.width, rect.height].map(f64::from)
    })
}

/// Compare all pages of a capture: only the boxes in `gaps` differ, and all of
/// them do, so that a repaired one leaves the list.
fn compare(oracle: &str, boxes: usize, gaps: &[&str]) {
    let oracle: Value = serde_json::from_str(oracle).unwrap();
    let mut wrong = Vec::new();
    let mut open = Vec::new();
    for (page, recorded) in oracle["pages"].as_object().unwrap() {
        let (size, scale) = page.split_once('@').unwrap();
        let scale: f64 = scale.parse().unwrap();
        let document = document(scale);
        let base = oracle["base"][size].as_str().unwrap();
        let mut built = Vec::new();
        for (name, given) in oracle["boxes"].as_object().unwrap() {
            let root = Element::create(&document, "div").unwrap();
            root.set_attribute("style", "display:flow-root").unwrap();
            document.body().append_child(&root).unwrap();
            let element = Element::create(&document, "div").unwrap();
            let style = format!("{base};{}", given["style"].as_str().unwrap());
            element.set_attribute("style", &style).unwrap();
            root.append_child(&element).unwrap();
            let mut inside = Vec::new();
            append(&document, &element, &given["content"], &mut inside);
            built.push((name, element, inside));
        }
        assert_eq!(built.len(), boxes, "boxes of {page}");
        for (name, element, inside) in built {
            let own = rect(&element);
            let origin = [own[0], own[1]];
            let size: [f64; 2] = serde_json::from_value(recorded[name][0].clone()).unwrap();
            let children: Vec<[f64; 4]> =
                serde_json::from_value(recorded[name][1].clone()).unwrap();
            assert_eq!(children.len(), inside.len(), "{page} {name}");
            let mut found = vec![units(own, origin, scale)];
            found.extend(inside.iter().map(|child| units(rect(child), origin, scale)));
            let mut expected = vec![units([0.0, 0.0, size[0], size[1]], [0.0; 2], scale)];
            expected.extend(
                children
                    .into_iter()
                    .map(|child| units(child, [0.0; 2], scale)),
            );
            let place = format!("{page} {name}");
            if found != expected && gaps.contains(&place.as_str()) {
                open.push(place);
            } else if found != expected {
                let show = |list: Vec<[i64; 4]>| -> Vec<[f64; 4]> {
                    list.iter()
                        .map(|rect| rect.map(|value| value as f64 / 64.0))
                        .collect()
                };
                wrong.push(format!(
                    "{page} {name}, in device pixels\n   Div    {:?}\n   Chrome {:?}",
                    show(found),
                    show(expected)
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(open, gaps, "a named gap is closed: take it off the list");
}

#[test]
fn a_line_has_the_room_beside_every_float_along_its_height() {
    compare(
        include_str!("../../../tests/fidelity/fixtures/inline-gaps-v1/floats-linux.json"),
        FLOAT_BOXES,
        &FLOAT_GAPS,
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "linux-oracle: FreeType fractional advance of loaded Ahem"
)]
fn text_is_as_wide_as_in_chrome() {
    compare(
        include_str!("../../../tests/fidelity/fixtures/inline-gaps-v1/widths-linux.json"),
        WIDTH_BOXES,
        &WIDTH_GAPS,
    );
}
