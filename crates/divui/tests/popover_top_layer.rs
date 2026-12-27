//! A showing popover is in the top layer (HTML "The popover attribute"; CSS
//! Position 4, "Top Layer"): it paints and is hit above every box of the
//! page whatever its `z-index`, its `::backdrop` is transparent and never
//! hit, and modal dialogs and popovers stack in the order they entered the
//! top layer. Removing a showing popover hides it without events.

use div::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// `(green, the other two channels sorted)`: red and blue swap between
/// RGBA and BGRA, green stays in place.
fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> (u8, [u8; 2]) {
    let offset = y * bitmap.stride() + x * 4;
    let pixels = bitmap.pixels();
    let mut others = [pixels[offset], pixels[offset + 2]];
    others.sort_unstable();
    (pixels[offset + 1], others)
}

const GREEN: (u8, [u8; 2]) = (255, [0, 0]);
/// Pure red or pure blue.
const RED_OR_BLUE: (u8, [u8; 2]) = (0, [0, 255]);

fn id(element: Option<Element>) -> Option<String> {
    element.and_then(|element| element.get_attribute("id").unwrap())
}

/// A 200×200 page under a red cover with `z-index: 1000`, and a green
/// 100×100 popover at the top left inside a half-transparent wrapper.
fn page() -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let wrapper = Element::create(&document, "div").unwrap();
    wrapper.set_attribute("style", "opacity: 0.5").unwrap();
    let popover = Element::create(&document, "div").unwrap();
    popover.set_attribute("id", "popover").unwrap();
    popover.set_attribute("popover", "").unwrap();
    popover
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 100px; height: 100px; \
             background-color: rgb(0, 255, 0)",
        )
        .unwrap();
    wrapper.append_child(&popover).unwrap();
    body.append_child(&wrapper).unwrap();
    let cover = Element::create(&document, "div").unwrap();
    cover.set_attribute("id", "cover").unwrap();
    cover
        .set_attribute(
            "style",
            "position: absolute; left: 0; top: 0; width: 200px; height: 200px; \
             z-index: 1000; background-color: rgb(255, 0, 0)",
        )
        .unwrap();
    body.append_child(&cover).unwrap();
    (document, popover)
}

#[test]
fn a_showing_popover_paints_and_is_hit_above_the_page() {
    let (document, popover) = page();
    assert_eq!(
        id(document.hit_test(50.0, 50.0).unwrap()).as_deref(),
        Some("cover")
    );
    popover.show_popover(None).unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(pixel(&bitmap, 50, 50), GREEN, "the popover is opaque green");
    // Its backdrop is transparent: the cover shows around it, undimmed.
    assert_eq!(pixel(&bitmap, 150, 150), RED_OR_BLUE);
    assert_eq!(
        id(document.hit_test(50.0, 50.0).unwrap()).as_deref(),
        Some("popover")
    );
    // The backdrop is never hit: a press beside the popover reaches the
    // page.
    assert_eq!(
        id(document.hit_test(150.0, 150.0).unwrap()).as_deref(),
        Some("cover")
    );
    popover.hide_popover().unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(
        pixel(&bitmap, 50, 50),
        RED_OR_BLUE,
        "hidden again under the red cover"
    );
    let style = popover.computed_style().unwrap();
    assert_eq!(style.display, div::typed_style::Display::None);
}

#[test]
fn modal_dialogs_and_popovers_stack_in_the_order_they_entered() {
    let (document, popover) = page();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog.set_attribute("id", "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 100px; height: 100px; \
             background-color: rgb(0, 0, 255)",
        )
        .unwrap();
    document.body().append_child(&dialog).unwrap();
    // A modal dialog makes the rest of the page inert, so the popover
    // opens first, then the dialog above it.
    popover.show_popover(None).unwrap();
    dialog.show_modal().unwrap();
    assert_eq!(
        id(document.hit_test(50.0, 50.0).unwrap()).as_deref(),
        Some("dialog")
    );
    // The blue dialog covers the green popover; the dialog's backdrop
    // dims the red cover beside them.
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(pixel(&bitmap, 50, 50), RED_OR_BLUE);
    assert_ne!(pixel(&bitmap, 150, 150), RED_OR_BLUE);
    // A popover shown inside the modal dialog goes above it.
    let inner = Element::create(&document, "div").unwrap();
    inner.set_attribute("id", "inner").unwrap();
    inner.set_attribute("popover", "manual").unwrap();
    inner
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 40px; height: 40px",
        )
        .unwrap();
    dialog.append_child(&inner).unwrap();
    inner.show_popover(None).unwrap();
    assert_eq!(
        id(document.hit_test(20.0, 20.0).unwrap()).as_deref(),
        Some("inner")
    );
    assert_eq!(
        id(document.hit_test(70.0, 70.0).unwrap()).as_deref(),
        Some("dialog")
    );
}

#[test]
fn removing_a_showing_popover_hides_it_without_events() {
    let (document, popover) = page();
    let events = Rc::new(RefCell::new(Vec::new()));
    for kind in ["beforetoggle", "toggle"] {
        let events = events.clone();
        popover
            .on(kind, move |event| {
                events
                    .borrow_mut()
                    .push(format!("{} {}", event.event_type, event.new_state))
            })
            .unwrap();
    }
    popover.show_popover(None).unwrap();
    document.begin_frame(16.0).unwrap();
    popover.detach().unwrap();
    assert!(!popover.is_popover_open().unwrap());
    document.begin_frame(32.0).unwrap();
    document.body().append_child(&popover).unwrap();
    document.begin_frame(48.0).unwrap();
    assert!(!popover.is_popover_open().unwrap());
    assert_eq!(*events.borrow(), ["beforetoggle open", "toggle open"]);
    assert_eq!(
        id(document.hit_test(50.0, 50.0).unwrap()).as_deref(),
        Some("cover")
    );
}

#[test]
fn a_popover_target_button_inside_its_popover_does_not_reopen_it() {
    let document = Document::new(200, 200).unwrap();
    let body = document.body();
    let popover = Element::create(&document, "div").unwrap();
    popover.set_attribute("id", "p").unwrap();
    popover.set_attribute("popover", "").unwrap();
    popover
        .set_attribute(
            "style",
            "margin: 0; left: 0; top: 0; width: 100px; height: 100px",
        )
        .unwrap();
    body.append_child(&popover).unwrap();
    // The close button inside the popover hides it, with itself as source.
    let close = Element::create(&document, "button").unwrap();
    close.set_attribute("popovertarget", "p").unwrap();
    close
        .set_attribute(
            "style",
            "display: block; width: 50px; height: 30px; margin: 0",
        )
        .unwrap();
    popover.append_child(&close).unwrap();
    let sources = Rc::new(RefCell::new(Vec::new()));
    let seen = sources.clone();
    let button = close.clone();
    popover
        .on("beforetoggle", move |event| {
            let from_button = event
                .source()
                .is_some_and(|source| source.is_same_node(&button).unwrap());
            seen.borrow_mut()
                .push((event.new_state.clone(), from_button))
        })
        .unwrap();
    popover.show_popover(None).unwrap();
    document.update_all().unwrap();
    let rect = close.bounding_rect().unwrap().unwrap();
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    for kind in [MouseEventType::Down, MouseEventType::Up] {
        document
            .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
            .unwrap();
    }
    assert!(!popover.is_popover_open().unwrap());
    assert_eq!(
        *sources.borrow(),
        [("open".to_owned(), false), ("closed".to_owned(), true)],
        "shown by script, hidden by the button inside it"
    );
}

#[test]
fn a_dialog_showing_as_a_popover_cannot_open_as_a_modal() {
    let document = Document::new(200, 200).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog.set_attribute("popover", "").unwrap();
    document.body().append_child(&dialog).unwrap();
    dialog.show_popover(None).unwrap();
    assert!(matches!(
        dialog.show_modal(),
        Err(div::Error::InvalidState(_))
    ));
    dialog.hide_popover().unwrap();
    dialog.show_modal().unwrap();
    // A modal dialog cannot show as a popover either.
    assert!(matches!(
        dialog.show_popover(None),
        Err(div::Error::InvalidState(_))
    ));
}
