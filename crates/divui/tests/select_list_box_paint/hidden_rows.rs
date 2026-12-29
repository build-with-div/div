//! Reduced from wpt/css_display/select-4-option-optgroup-display-none.

use div::prelude::*;

fn list_box(multiple: bool, scale: f64, width: u32) -> (Document, Element) {
    let doc = Document::with_font_collection(
        ViewportMetrics::from_logical_size(120.0, 80.0, scale).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap();
    let select = Element::create(&doc, "select").unwrap();
    select.set_attribute("size", "4").unwrap();
    if multiple {
        select.set_attribute("multiple", "").unwrap();
    }
    select.set_native_appearance(false).unwrap();
    select
        .set_attribute(
            "style",
            &format!(
                "position:absolute; left:0; top:0; box-sizing:content-box;
                 width:{width}px; height:68px; border:1px solid gray;
                 color:red; background:white; font:13.333333px Ahem"
            ),
        )
        .unwrap();
    doc.body().append_child(&select).unwrap();
    (doc, select)
}

fn child(doc: &Document, parent: &Element, tag: &str, display: Display) -> Element {
    let element = Element::create(doc, tag).unwrap();
    element.set_display(display).unwrap();
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn a_visible_group_with_a_hidden_option_matches_the_empty_group() {
    for multiple in [false, true] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (doc, select) = list_box(multiple, scale, 4);
            let group = child(&doc, &select, "optgroup", Display::Block);
            let empty = doc.render_to_bitmap().unwrap();
            let option = child(&doc, &group, "option", Display::None);
            option.set_text("option").unwrap();
            let hidden = doc.render_to_bitmap().unwrap();
            assert_eq!(hidden, empty, "multiple={multiple}, scale={scale}");
            option.set_display(Display::Block).unwrap();
            assert_ne!(doc.render_to_bitmap().unwrap(), empty);
        }
    }
}

#[test]
fn hidden_rows_leave_the_next_visible_option_in_first_place() {
    for multiple in [false, true] {
        let render = |hidden| {
            let (doc, select) = list_box(multiple, 1.0, 112);
            if hidden {
                child(&doc, &select, "option", Display::None)
                    .set_text("hidden")
                    .unwrap();
                let group = child(&doc, &select, "optgroup", Display::None);
                group.set_attribute("label", "group").unwrap();
                child(&doc, &group, "option", Display::Block)
                    .set_text("child")
                    .unwrap();
            }
            let group = child(&doc, &select, "optgroup", Display::Block);
            if hidden {
                child(&doc, &group, "option", Display::None)
                    .set_text("nested")
                    .unwrap();
            }
            child(&doc, &group, "option", Display::Block)
                .set_text("OK")
                .unwrap();
            doc.render_to_bitmap().unwrap()
        };
        assert_eq!(render(true), render(false), "multiple={multiple}");
    }
}
