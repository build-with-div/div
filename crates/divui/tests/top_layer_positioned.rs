//! Positioned boxes inside a top-layer element belong to its layer: a
//! `position: fixed` or `sticky` descendant of a modal dialog paints above
//! the dialog's `::backdrop`, at its own position (CSS Position 4, "Top
//! Layer"; CSS Position 3).

use div::prelude::*;

fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 4].try_into().unwrap()
}

fn green(bitmap: &Bitmap, x: usize, y: usize) -> bool {
    let [a, b, c, _] = pixel(bitmap, x, y);
    b == 255 && a == 0 && c == 0
}

fn modal_with_child(child_style: &str) -> Document {
    let document = Document::new(200, 200).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "padding: 0; border: none; width: 40px; height: 40px; overflow: visible; \
             background-color: rgb(255, 255, 255)",
        )
        .unwrap();
    let child = Element::create(&document, "div").unwrap();
    child.set_attribute("style", child_style).unwrap();
    dialog.append_child(&child).unwrap();
    document.body().append_child(&dialog).unwrap();
    // An opaque blue backdrop hides the page.
    dialog
        .set_backdrop_style(&div::style! { background-color: rgb(0, 0, 255) })
        .unwrap();
    dialog.show_modal().unwrap();
    document
}

#[test]
fn a_fixed_child_paints_above_the_backdrop_at_its_viewport_position() {
    let document = modal_with_child(
        "position: fixed; top: 0; left: 0; width: 20px; height: 20px; \
         background-color: rgb(0, 255, 0)",
    );
    let bitmap = document.render_to_bitmap().unwrap();
    assert!(green(&bitmap, 5, 5), "{:?}", pixel(&bitmap, 5, 5));
    assert!(!green(&bitmap, 30, 30));
    // A press there reaches the child, above the backdrop.
    let hit = document.hit_test(5.0, 5.0).unwrap().unwrap();
    assert_eq!(hit.bounding_rect().unwrap().unwrap().width, 20.0);
}

#[test]
fn a_sticky_child_paints_above_the_backdrop_in_the_dialog() {
    let document = modal_with_child(
        "position: sticky; top: 0; width: 20px; height: 20px; \
         background-color: rgb(0, 255, 0)",
    );
    let bitmap = document.render_to_bitmap().unwrap();
    // The dialog is centred: (80, 80) to (120, 120).
    assert!(green(&bitmap, 85, 85), "{:?}", pixel(&bitmap, 85, 85));
}
