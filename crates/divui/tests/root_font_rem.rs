//! `rem` is relative to the root element's font size (CSS Values 4): the
//! document's `html`, not the viewport above it.

use div::prelude::*;

#[test]
fn rem_follows_the_font_size_of_html() {
    let document = Document::new(400, 300).unwrap();
    document
        .document_element()
        .set_attribute("style", "font-size: 20px")
        .unwrap();
    let element = Element::create(&document, "div").unwrap();
    element
        .set_attribute("style", "width: 2rem; height: 3rem; font-size: 0.5rem")
        .unwrap();
    document.body().append_child(&element).unwrap();
    let style = element.computed_style().unwrap();
    assert_eq!(style.font_size, 10.0);
    let rect = element.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (40.0, 60.0));
}
