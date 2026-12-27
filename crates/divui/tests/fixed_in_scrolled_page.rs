//! A `position: fixed` box whose containing block is the viewport doesn't
//! move with the root scroller (CSS Position 3 §3.2): its client rect, hit
//! testing and paint all stay where the viewport puts it.

use div::prelude::*;

fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 3] {
    let offset = y * bitmap.stride() + x * 4;
    let mut channels = [
        bitmap.pixels()[offset],
        bitmap.pixels()[offset + 1],
        bitmap.pixels()[offset + 2],
    ];
    channels.sort_unstable();
    channels
}

/// A 400×300 page, 1500px tall, with a green fixed box at (100, 100),
/// 200×100, scrolled down by 600px.
fn page(fixed_style: &str) -> (Document, Element) {
    let document = Document::new(400, 300).unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    let tall = Element::create(&document, "div").unwrap();
    tall.set_attribute("style", "height: 1500px").unwrap();
    document.body().append_child(&tall).unwrap();
    let fixed = Element::create(&document, "div").unwrap();
    fixed
        .set_attribute(
            "style",
            &format!(
                "position: fixed; top: 100px; left: 100px; width: 200px; height: 100px; \
                 background-color: rgb(0, 255, 0); {fixed_style}"
            ),
        )
        .unwrap();
    document.body().append_child(&fixed).unwrap();
    document.update_all().unwrap();
    document.document_element().scroll_to(0.0, 600.0).unwrap();
    document.update_all().unwrap();
    assert_eq!(document.document_element().scroll_top().unwrap(), 600.0);
    (document, fixed)
}

#[test]
fn a_fixed_box_stays_in_the_viewport_when_the_page_scrolls() {
    let (document, fixed) = page("");
    assert_eq!(report(&document, &fixed), EXPECTED);
}

/// What a fixed box at (100, 100), 200×100, in the viewport reports:
/// its client rect, whether a press at its centre hits it, and whether its
/// centre and the point 100px below paint green.
const EXPECTED: ((f32, f32, f32, f32), bool, bool, bool) =
    ((100.0, 100.0, 200.0, 100.0), true, true, false);

fn report(document: &Document, fixed: &Element) -> ((f32, f32, f32, f32), bool, bool, bool) {
    let rect = fixed.bounding_rect().unwrap().unwrap();
    let hit = document
        .hit_test(200.0, 150.0)
        .unwrap()
        .is_some_and(|hit| hit.is_same_node(fixed).unwrap());
    let bitmap = document.render_to_bitmap().unwrap();
    (
        (rect.x, rect.y, rect.width, rect.height),
        hit,
        pixel(&bitmap, 200, 150) == [0, 0, 255],
        pixel(&bitmap, 200, 250) == [0, 0, 255],
    )
}

/// After a first frame, scrolling again keeps the fixed box in place.
#[test]
fn a_fixed_box_stays_put_when_a_painted_page_scrolls() {
    let (document, fixed) = page("");
    assert_eq!(report(&document, &fixed), EXPECTED);
    document.document_element().scroll_by(0.0, 200.0).unwrap();
    document.update_all().unwrap();
    assert_eq!(report(&document, &fixed), EXPECTED);
}

/// A 400×300 page, 1500px tall, holding `build`'s boxes, scrolled by 600px.
fn scrolled(build: impl FnOnce(&Document) -> Element) -> (Document, Element) {
    let document = Document::new(400, 300).unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    let tall = Element::create(&document, "div").unwrap();
    tall.set_attribute("style", "height: 1500px").unwrap();
    document.body().append_child(&tall).unwrap();
    let target = build(&document);
    document.update_all().unwrap();
    document.document_element().scroll_to(0.0, 600.0).unwrap();
    document.update_all().unwrap();
    (document, target)
}

fn element(document: &Document, parent: &Element, style: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

const FIXED: &str = "position: fixed; top: 100px; left: 100px; width: 200px; height: 100px; \
    background-color: rgb(0, 255, 0)";

fn top(element: &Element) -> f32 {
    element.bounding_rect().unwrap().unwrap().y
}

/// The client rects, `offsetTop` and `offsetParent` of a fixed box don't
/// move with the root scroller either.
#[test]
fn a_fixed_boxs_client_rects_and_offsets_ignore_the_root_scroll() {
    let (_document, fixed) = scrolled(|document| element(document, &document.body(), FIXED));
    let rects = fixed.client_rects().unwrap();
    assert_eq!(rects.iter().map(|rect| rect.y).collect::<Vec<_>>(), [100.0]);
    assert_eq!(fixed.offset_top().unwrap(), 100);
    assert!(fixed.offset_parent().unwrap().is_none());
}

/// Under a transformed ancestor a fixed box's containing block is that
/// ancestor (CSS Transforms 1 §2), so it scrolls with the page.
#[test]
fn a_fixed_box_under_a_transform_scrolls_with_the_page() {
    let (document, fixed) = scrolled(|document| {
        let wrapper = element(
            document,
            &document.body(),
            "position: absolute; top: 0; left: 0; transform: translateX(0)",
        );
        element(document, &wrapper, FIXED)
    });
    assert_eq!(top(&fixed), -500.0);
    let hit = document.hit_test(200.0, 150.0).unwrap();
    assert!(!hit.is_some_and(|hit| hit.is_same_node(&fixed).unwrap()));
}

/// A fixed box inside a fixed box, and one inside a scrolled container,
/// keep the viewport as their containing block.
#[test]
fn nested_fixed_boxes_stay_in_the_viewport() {
    let (document, inner) = scrolled(|document| {
        let outer = element(document, &document.body(), FIXED);
        element(
            document,
            &outer,
            "position: fixed; top: 20px; left: 20px; width: 50px; height: 50px; \
             background-color: rgb(0, 0, 255)",
        )
    });
    assert_eq!(top(&inner), 20.0);
    let hit = document.hit_test(40.0, 40.0).unwrap();
    assert!(hit.is_some_and(|hit| hit.is_same_node(&inner).unwrap()));

    let (document, fixed) = scrolled(|document| {
        let scroller = element(document, &document.body(), "height: 100px; overflow: auto");
        element(document, &scroller, "height: 400px");
        let fixed = element(document, &scroller, FIXED);
        document.update_all().unwrap();
        scroller.scroll_to(0.0, 50.0).unwrap();
        fixed
    });
    assert_eq!(report(&document, &fixed), EXPECTED);
}

/// A sticky box at `top: 0`, first in a 1500px section at the top of the
/// scrolled page, sticks to the viewport.
#[test]
fn a_sticky_box_sticks_to_the_viewport_top() {
    let (document, sticky) = scrolled(|document| {
        let body = document.body();
        let section = Element::create(document, "div").unwrap();
        section.set_attribute("style", "height: 1500px").unwrap();
        body.insert_before(&section, &body.first_child().unwrap().unwrap())
            .unwrap();
        element(
            document,
            &section,
            "position: sticky; top: 0; height: 20px; background-color: rgb(0, 255, 0)",
        )
    });
    assert_eq!(top(&sticky), 0.0);
    let hit = document.hit_test(10.0, 10.0).unwrap();
    assert!(hit.is_some_and(|hit| hit.is_same_node(&sticky).unwrap()));
}

/// A modal dialog opened in a scrolled page is centred in the viewport,
/// reported and hit there. The viewport's 15px vertical scrollbar leaves
/// 385px across.
#[test]
fn a_modal_dialog_in_a_scrolled_page_is_centred_in_the_viewport() {
    let (document, dialog) = scrolled(|document| {
        let dialog = Element::create(document, "dialog").unwrap();
        dialog
            .set_attribute(
                "style",
                "width: 100px; height: 60px; padding: 0; border: none",
            )
            .unwrap();
        document.body().append_child(&dialog).unwrap();
        dialog
    });
    dialog.show_modal().unwrap();
    document.update_all().unwrap();
    let rect = dialog.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.x, rect.y), (142.5, 120.0), "{rect:?}");
    let hit = document.hit_test(200.0, 150.0).unwrap();
    assert!(hit.is_some_and(|hit| hit.is_same_node(&dialog).unwrap()));
}
