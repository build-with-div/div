//! A top-layer element's containing block is the viewport's (CSS Position 4,
//! "Top Layer"), whatever its ancestors establish: a modal dialog inside a
//! transformed box is still centred in the viewport.

use div::prelude::*;

fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 4].try_into().unwrap()
}

fn modal_inside(ancestor_style: &str) -> (Document, Element) {
    let document = Document::new(400, 300).unwrap();
    let ancestor = Element::create(&document, "div").unwrap();
    ancestor.set_attribute("style", ancestor_style).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "padding: 0; border: none; width: 100px; height: 50px; \
             background-color: rgb(0, 255, 0)",
        )
        .unwrap();
    ancestor.append_child(&dialog).unwrap();
    document.body().append_child(&ancestor).unwrap();
    dialog
        .set_backdrop_style(&div::style! { display: none })
        .unwrap();
    dialog.show_modal().unwrap();
    (document, dialog)
}

fn assert_centred(ancestor_style: &str) {
    let (document, dialog) = modal_inside(ancestor_style);
    let rect = dialog.bounding_rect().unwrap().unwrap();
    assert_eq!(
        (rect.x, rect.y, rect.width, rect.height),
        (150.0, 125.0, 100.0, 50.0),
        "{ancestor_style}"
    );
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(
        pixel(&bitmap, 200, 150)[1],
        255,
        "{ancestor_style}: green at the centre"
    );
    assert_eq!(
        pixel(&bitmap, 155, 130)[1],
        255,
        "{ancestor_style}: green at the top left"
    );
}

#[test]
fn a_transformed_ancestor_does_not_hold_a_modal_dialog() {
    assert_centred("transform: translate(30px, 20px); width: 50px; height: 50px; overflow: hidden");
}
