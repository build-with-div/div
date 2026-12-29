//! Numeric cases from calc-v1 and the panel capture, including inheritance.

use div::prelude::*;

#[test]
fn font_shorthand_keeps_the_same_numeric_precision_as_line_height() {
    let doc = Document::new(320, 240).unwrap();
    for font in ["14px/1.4285714 Arial", "14px / 1.4285714 Arial"] {
        let text = Element::create(&doc, "div").unwrap();
        text.set_attribute("style", &format!("font:{font}"))
            .unwrap();
        text.set_text("a").unwrap();
        doc.body().append_child(&text).unwrap();
        assert_eq!(text.bounding_rect().unwrap().unwrap().height, 20., "{font}");
    }
}

#[test]
fn line_box_and_font_units_use_the_inherited_factor_at_their_own_size() {
    for (leading, root_size, root_height, child_size, child_height) in [
        ("calc(1 / .75)", 12., 16., 15., 19.984375),
        ("calc(1 / 3)", 12., 4., 13.5, 4.484375),
        ("1.4285714", 14., 20., 15.75, 22.5),
    ] {
        let doc = Document::new(320, 240).unwrap();
        let root = doc.document_element();
        root.set_attribute(
            "style",
            &format!("font-size:{root_size}px;line-height:{leading}"),
        )
        .unwrap();
        let child = Element::create(&doc, "div").unwrap();
        child
            .set_attribute(
                "style",
                &format!("font-size:{child_size}px;width:1lh;margin-left:1rlh"),
            )
            .unwrap();
        child.set_text("a").unwrap();
        doc.body().append_child(&child).unwrap();

        let parent = root.computed_style().unwrap();
        let style = child.computed_style().unwrap();
        let LineHeight::Number(factor) = parent.line_height else {
            panic!("{leading} lost its unitless value");
        };
        assert_eq!(style.line_height, parent.line_height, "{leading}");
        assert_eq!(
            LineHeight::number_to_px(factor, parent.font_size),
            root_height,
            "{leading}"
        );
        assert_eq!(style.margin_left.value(), root_height, "{leading} 1rlh");
        let rect = child.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.width, child_height, "{leading} 1lh");
        assert_eq!(rect.height, child_height, "{leading} one line");
    }
}
