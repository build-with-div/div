//! Public API cases from the pinned Chromium 147 text-limits capture.

use div::{Document, Element};

fn oracle() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/text-limits-v1/chromium-linux.json"
    ))
    .unwrap()
}

#[test]
fn textarea_default_is_child_text_even_with_a_value_attribute() {
    let capture = oracle();
    assert_eq!(capture["chromium"], "147.0.7727.50");
    let document = Document::new(400, 300).unwrap();
    let form = Element::create(&document, "form").unwrap();
    let area = Element::create(&document, "textarea").unwrap();
    document.body().append_child(&form).unwrap();
    form.append_child(&area).unwrap();
    let read = |step: usize| {
        let row = &capture["textarea"][step];
        let expected = row[1].as_str().unwrap();
        assert_eq!(
            area.control_value().unwrap().as_deref(),
            Some(expected),
            "{}",
            row[0]
        );
    };
    read(0);
    area.set_text("one").unwrap();
    read(1);
    area.create_text_child("\ntwo").unwrap();
    read(2);
    area.set_attribute("value", "attribute").unwrap();
    read(3);
    area.set_text("").unwrap();
    read(4);
    area.create_text_child("a").unwrap();
    let bold = Element::create(&document, "b").unwrap();
    bold.set_text("bold").unwrap();
    area.append_child(&bold).unwrap();
    area.create_text_child("c").unwrap();
    read(5);
    area.set_text("\nx\r\ny\rz").unwrap();
    read(6);
    area.set_control_value("typed").unwrap();
    assert_eq!(
        area.get_attribute("value").unwrap().as_deref(),
        Some("attribute")
    );
    read(7);
    area.set_text("later").unwrap();
    read(8);
    form.reset().unwrap();
    read(9);
    area.set_text("after reset").unwrap();
    read(10);
}

fn ahem_document(capture: &serde_json::Value) -> Document {
    use std::sync::Arc;

    let document = Document::new(320, 240).unwrap();
    document
        .register_font_face(
            Arc::<[u8]>::from(include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice()),
            div::FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document
        .body()
        .set_attribute("style", capture["body"].as_str().unwrap())
        .unwrap();
    document
}

type Ids = std::collections::BTreeMap<String, Element>;

fn build(document: &Document, parent: &Element, node: &serde_json::Value, ids: &mut Ids) {
    if let Some(text) = node.as_str() {
        parent.create_text_child(text).unwrap();
        return;
    }
    let child = Element::create(document, node[0].as_str().unwrap()).unwrap();
    for (name, value) in node[1].as_object().unwrap() {
        let value = value.as_str().unwrap();
        child.set_attribute(name, value).unwrap();
        if name == "id" {
            ids.insert(value.to_owned(), child.clone());
        }
    }
    for item in node[2].as_array().unwrap() {
        build(document, &child, item, ids);
    }
    parent.append_child(&child).unwrap();
}

fn spans(mut dark_at: impl FnMut(usize) -> bool, end: usize) -> Vec<[usize; 2]> {
    let mut spans = Vec::new();
    let mut start = None;
    for at in 0..=end {
        match (at < end && dark_at(at), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                spans.push([from, at]);
                start = None;
            }
            _ => {}
        }
    }
    spans
}

fn assert_layout(capture: &serde_json::Value, name: &str) {
    let document = ahem_document(capture);
    let case = &capture["layouts"][name];
    let mut ids = Ids::new();
    for node in case["children"].as_array().unwrap() {
        build(&document, &document.body(), node, &mut ids);
    }
    for (id, box_) in case["boxes"].as_object().unwrap() {
        let rect = ids[id].bounding_rect().unwrap().unwrap();
        let expected: [f32; 4] = serde_json::from_value(box_["rect"].clone()).unwrap();
        assert_eq!(
            [rect.x, rect.y, rect.width, rect.height],
            expected,
            "{name}: {id}"
        );
    }
    let bitmap = document.render_to_bitmap().unwrap();
    let dark = |x, y| bitmap.pixels()[y * bitmap.stride() + x * 4] < 128;
    for row in case["rows"].as_array().unwrap() {
        let y = row[0].as_u64().unwrap() as usize;
        let expected: Vec<[usize; 2]> = serde_json::from_value(row[1].clone()).unwrap();
        assert_eq!(
            spans(|x| dark(x, y), bitmap.width() as usize),
            expected,
            "{name}: row {y}"
        );
    }
    for column in case["columns"].as_array().unwrap() {
        let x = column[0].as_u64().unwrap() as usize;
        let expected: Vec<[usize; 2]> = serde_json::from_value(column[1].clone()).unwrap();
        assert_eq!(
            spans(|y| dark(x, y), bitmap.height() as usize),
            expected,
            "{name}: column {x}"
        );
    }
}

#[test]
fn legacy_clamp_needs_the_vertical_legacy_box() {
    let capture = oracle();
    for name in [
        "clamp-2",
        "clamp-exact",
        "clamp-block",
        "clamp-flow-root",
        "clamp-in-grid",
    ] {
        assert_layout(&capture, name);
    }
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    for text in ["0", "-1", "2.5", "auto", "3 'x'"] {
        assert!(div.set_style("-webkit-line-clamp", text).is_err(), "{text}");
    }
    for text in ["none", "1", "3", "calc(1 + 1)", "var(--limit, 2)"] {
        div.set_style("-webkit-line-clamp", text).unwrap();
    }
}

#[test]
fn standard_clamp_does_not_require_legacy_display() {
    // CSS Overflow 4, § Line Clamping: the Nth line stays in flow, and
    // remaining lines are discarded. This count uses the capture's font.
    let capture = oracle();
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    div.set_attribute("style", "width:100px; line-clamp:2")
        .unwrap();
    div.set_text("aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk")
        .unwrap();
    document.body().append_child(&div).unwrap();
    assert_eq!(div.bounding_rect().unwrap().unwrap().height, 20.0);
    div.set_style("line-clamp", "none").unwrap();
    assert_eq!(div.bounding_rect().unwrap().unwrap().height, 60.0);
}
