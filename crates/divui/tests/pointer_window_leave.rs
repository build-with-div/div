//! A pointer that leaves the window leaves its whole hover path, as Chromium
//! does when the mouse leaves the page (RFC 0001, state sources).

use div::prelude::*;
use div::{PointerInput, PointerInputKind};
use std::cell::RefCell;
use std::rc::Rc;

fn block(document: &Document, parent: &Element) -> Element {
    let element = Element::create(document, "div").unwrap();
    element
        .set_property(StyleProperty::Height, LengthValue::px(40.0).into())
        .unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn record(log: &Rc<RefCell<Vec<String>>>, element: &Element, name: &'static str) {
    for event in [
        "mouseleave",
        "mouseenter",
        "pointerleave",
        "pointerenter",
        "pointercancel",
        "mousecancel",
        "click",
    ] {
        let log = log.clone();
        element
            .on(event, move |_| {
                log.borrow_mut().push(format!("{event} {name}"))
            })
            .unwrap();
    }
}

#[test]
fn leaving_the_window_leaves_the_hover_path_innermost_first() {
    let document = Document::new(100, 80).unwrap();
    let outer = block(&document, &document.body());
    let inner = block(&document, &outer);
    document.update_all().unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    record(&log, &outer, "outer");
    record(&log, &inner, "inner");

    let mouse = |kind| {
        document
            .dispatch_pointer_input(PointerInput::mouse(kind, 10.0, 10.0))
            .unwrap()
    };
    mouse(PointerInputKind::Move);
    assert_eq!(
        *log.borrow(),
        [
            "pointerenter outer",
            "pointerenter inner",
            "mouseenter outer",
            "mouseenter inner"
        ]
    );
    log.borrow_mut().clear();

    mouse(PointerInputKind::Leave);
    assert_eq!(
        *log.borrow(),
        [
            "pointerleave inner",
            "pointerleave outer",
            "mouseleave inner",
            "mouseleave outer"
        ]
    );
    assert!(!inner.is_hovered().unwrap());
    assert!(!outer.is_hovered().unwrap());
    log.borrow_mut().clear();

    // Nothing is hovered, so a second leave dispatches nothing.
    mouse(PointerInputKind::Leave);
    assert!(log.borrow().is_empty());
}

#[test]
fn a_drag_leaves_the_window_only_after_its_release() {
    let document = Document::new(100, 80).unwrap();
    let outer = block(&document, &document.body());
    let inner = block(&document, &outer);
    document.update_all().unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    record(&log, &inner, "inner");

    let mouse = |kind| {
        document
            .dispatch_pointer_input(PointerInput::mouse(kind, 10.0, 10.0))
            .unwrap()
    };
    mouse(PointerInputKind::Down);
    assert!(inner.is_active().unwrap());
    // Windows reports a leave at the first move outside, with the button held.
    mouse(PointerInputKind::Leave);
    assert!(inner.is_active().unwrap());
    assert!(inner.is_hovered().unwrap());
    mouse(PointerInputKind::Move);
    mouse(PointerInputKind::Up);
    mouse(PointerInputKind::Leave);
    assert_eq!(
        *log.borrow(),
        [
            "pointerenter inner",
            "mouseenter inner",
            "click inner",
            "pointerleave inner",
            "mouseleave inner"
        ]
    );
}

/// The release that would drop dragged text went to another program, so the
/// text stays where it was.
#[test]
fn text_dragged_in_a_field_is_dropped_only_by_a_release() {
    for (end, expected) in [
        (PointerInputKind::Up, false),
        (PointerInputKind::ReleaseMissed, true),
        (PointerInputKind::Cancel, true),
    ] {
        let document = Document::new(400, 80).unwrap();
        let field = Element::create(&document, "input").unwrap();
        field.set_attribute("value", "some words").unwrap();
        document.body().append_child(&field).unwrap();
        document.update_all().unwrap();
        let bounds = field.bounding_rect().unwrap().unwrap();
        let y = bounds.y + bounds.height / 2.0;
        let mouse = |kind, x: f32, clicks| {
            let input = PointerInput::mouse(kind, bounds.x + x, y);
            document
                .dispatch_pointer_input(input.with_click_count(clicks))
                .unwrap()
        };
        // Select the first word, then drag it behind the second.
        mouse(PointerInputKind::Down, 8.0, 2);
        mouse(PointerInputKind::Up, 8.0, 2);
        mouse(PointerInputKind::Down, 8.0, 1);
        mouse(PointerInputKind::Move, 120.0, 1);
        mouse(end, 120.0, 1);
        mouse(PointerInputKind::Move, 60.0, 1);
        assert_eq!(
            field.control_value().unwrap().as_deref() == Some("some words"),
            expected,
            "{end:?}"
        );
    }
}
