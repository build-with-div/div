//! A `background-attachment: fixed` picture stays where the viewport puts it
//! while the content that shows it scrolls (CSS Backgrounds 3, section 2.5):
//! "the background is fixed with regard to the viewport", and "even if the
//! element has a scrolling mechanism, a fixed background doesn't move with
//! the element".

use div::prelude::*;

/// Red in the viewport's first 100 pixels and green below.
const STRIPES: &str = "linear-gradient(rgb(255, 0, 0) 100px, rgb(0, 255, 0) 100px)";
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

fn element(document: &Document, parent: &Element, style: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn page() -> Document {
    let document = Document::new(400, 300).unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    document
}

/// The colours at x 20 of these rows, as red, green and blue.
fn rows<const N: usize>(document: &Document, at: [usize; N]) -> [[u8; 3]; N] {
    document.update_all().unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    at.map(|y| {
        let offset = y * bitmap.stride() + 20 * 4;
        let pixel = &bitmap.pixels()[offset..offset + 3];
        [pixel[0], pixel[1], pixel[2]]
    })
}

fn scroll_page(document: &Document, to: f64) {
    document.update_all().unwrap();
    let root = document.document_element();
    root.scroll_to(0.0, to).unwrap();
    assert_eq!(root.scroll_top().unwrap(), to);
}

const EDGES: [usize; 4] = [10, 98, 102, 250];
const FIXED: [[u8; 3]; 4] = [RED, RED, GREEN, GREEN];

#[test]
fn a_fixed_background_stays_when_the_page_scrolls() {
    let document = page();
    element(
        &document,
        &document.body(),
        &format!("height: 1500px; background: {STRIPES} fixed"),
    );
    assert_eq!(rows(&document, EDGES), FIXED);
    // Each offset follows a painted frame, so nothing kept may move instead.
    for to in [600.0, 637.0, 40.0, 0.0] {
        scroll_page(&document, to);
        assert_eq!(rows(&document, EDGES), FIXED, "{to}");
    }
}

#[test]
fn a_fixed_background_of_the_body_covers_the_scrolled_page() {
    let document = page();
    document
        .body()
        .set_attribute("style", &format!("margin: 0; background: {STRIPES} fixed"))
        .unwrap();
    element(&document, &document.body(), "height: 1500px");
    for to in [0.0, 600.0, 637.0] {
        scroll_page(&document, to);
        assert_eq!(rows(&document, EDGES), FIXED, "{to}");
    }
}

#[test]
fn a_fixed_background_stays_in_a_scrolled_box_of_a_scrolled_page() {
    let document = page();
    element(&document, &document.body(), "height: 700px");
    let scroller = element(
        &document,
        &document.body(),
        "height: 280px; overflow: hidden",
    );
    element(
        &document,
        &scroller,
        &format!("height: 900px; background: {STRIPES} fixed"),
    );
    element(&document, &document.body(), "height: 900px");
    for (page, inner) in [(700.0, 0.0), (700.0, 130.0), (690.0, 130.0), (690.0, 215.0)] {
        scroll_page(&document, page);
        scroller.scroll_to(0.0, inner).unwrap();
        assert_eq!(rows(&document, EDGES), FIXED, "{page} {inner}");
    }
}

/// The box undoes the page's scrolling itself, which must not count twice.
#[test]
fn a_fixed_background_stays_in_a_fixed_box() {
    let document = page();
    element(&document, &document.body(), "height: 1500px");
    element(
        &document,
        &document.body(),
        &format!("position: fixed; inset: 0; background: {STRIPES} fixed"),
    );
    for to in [0.0, 600.0] {
        scroll_page(&document, to);
        assert_eq!(rows(&document, EDGES), FIXED, "{to}");
    }
}

#[test]
fn other_backgrounds_still_scroll_with_the_page() {
    let document = page();
    element(
        &document,
        &document.body(),
        &format!("height: 1500px; background: {STRIPES} no-repeat"),
    );
    scroll_page(&document, 50.0);
    assert_eq!(rows(&document, [10, 48, 52, 102]), [RED, RED, GREEN, GREEN]);
}
