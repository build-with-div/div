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
