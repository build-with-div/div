//! A button sits on the line with its last line's baseline, like an inline
//! block, and without lines with the end of its content box. The numbers are
//! pinned Chromium 147's (147.0.7727.50, Ahem, recorded on 26 December 2026
//! at 1x; experiment `chrome_table_fixes.py`): the top of an Ahem `X` before
//! the button on the same line.

use div::prelude::*;
use div::StylePreset;

#[test]
fn a_button_sits_on_its_last_line() {
    let cases: [(&str, &[&str], f32); 3] = [
        ("font:20px/1 Ahem;padding:0;border:0", &["a", "b"], 20.0),
        (
            "font:20px/1 Ahem;padding:0;border:0;width:200px;column-count:2;column-gap:0",
            &["a", "b", "c", "d"],
            60.0,
        ),
        (
            "padding:3px;border:2px solid;width:30px;height:30px",
            &[],
            9.0,
        ),
    ];
    for (style, blocks, x_top) in cases {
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
        let button = Element::create(&document, "button").unwrap();
        button.set_attribute("style", style).unwrap();
        line.append_child(&button).unwrap();
        for block in blocks {
            let div = Element::create(&document, "div").unwrap();
            div.append_node(&document.create_text_node(block).unwrap())
                .unwrap();
            button.append_child(&div).unwrap();
        }
        let found = x.bounding_rect().unwrap().unwrap();
        let button_top = button.bounding_rect().unwrap().unwrap().y;
        assert_eq!((found.y, button_top), (x_top, 0.0), "{style}");
    }
}
