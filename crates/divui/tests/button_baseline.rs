//! Where a button sits on its line. A `<button>` element sits with its last
//! line's baseline, like an inline block, and without lines with the end of
//! its content box. An `<input>` with the button role sits with the baseline
//! of its own text. The numbers are pinned Chromium 147's (147.0.7727.50,
//! Ahem, recorded on 26 December 2026 at 1x and 1.25x with the same results;
//! experiments `chrome_table_fixes.py` and `chrome_submit_baseline.py`): the
//! top of an Ahem `X` before the control on the same line.

use div::prelude::*;
use div::StylePreset;

const AHEM: &str = "font:20px/1 Ahem;padding:0;border:0";

/// Lay out `X` and the control on one line; give the `X`'s top and the
/// control's top.
fn tops(tag: &str, attributes: &[(&str, &str)], style: &str, blocks: &[&str]) -> (f32, f32) {
    let document = Document::new(800, 600).unwrap();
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
    let line = Element::create(&document, "div").unwrap();
    line.set_attribute("style", "font:20px/1 Ahem").unwrap();
    body.append_child(&line).unwrap();
    let x = Element::create(&document, "span").unwrap();
    x.append_node(&document.create_text_node("X").unwrap())
        .unwrap();
    line.append_child(&x).unwrap();
    let control = Element::create(&document, tag).unwrap();
    for (name, value) in attributes {
        control.set_attribute(name, value).unwrap();
    }
    control.set_attribute("style", style).unwrap();
    line.append_child(&control).unwrap();
    for block in blocks {
        let div = Element::create(&document, "div").unwrap();
        div.append_node(&document.create_text_node(block).unwrap())
            .unwrap();
        control.append_child(&div).unwrap();
    }
    (
        x.bounding_rect().unwrap().unwrap().y,
        control.bounding_rect().unwrap().unwrap().y,
    )
}

#[test]
fn a_button_sits_on_its_last_line() {
    let columns = format!("{AHEM};width:200px;column-count:2;column-gap:0");
    let cases: [(&str, &[&str], f32); 3] = [
        (AHEM, &["a", "b"], 20.0),
        (&columns, &["a", "b", "c", "d"], 60.0),
        (
            "padding:3px;border:2px solid;width:30px;height:30px",
            &[],
            9.0,
        ),
    ];
    for (style, blocks, x_top) in cases {
        assert_eq!(tops("button", &[], style, blocks), (x_top, 0.0), "{style}");
    }
}

#[test]
fn a_button_input_sits_on_its_text() {
    let padded = format!("{AHEM};padding:5px 0 9px;border:2px solid");
    let tall = format!("{AHEM};height:60px");
    let cases: [(&str, &str, f32); 5] = [
        ("submit", AHEM, 0.0),
        ("submit", &padded, 7.0),
        ("submit", &tall, 20.0),
        ("button", AHEM, 0.0),
        ("reset", AHEM, 0.0),
    ];
    for (kind, style, x_top) in cases {
        let attributes = [("type", kind), ("value", "ab")];
        assert_eq!(
            tops("input", &attributes, style, &[]),
            (x_top, 0.0),
            "{kind} {style}"
        );
    }
}
