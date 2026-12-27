//! A pointer listener that destroys elements the same input still has to
//! reach: hover content closed by the event that leaves it, a row removed by
//! its own button. The elements that remain get their events (UI Events,
//! "mouse event order"; Pointer Events, "boundary events"), and the input
//! ends without an error.

use div::prelude::*;
use div::{PointerInput, PointerInputKind};
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

const TOUCH: PointerId = PointerId(2);

fn document() -> Document {
    let document = Document::new(300, 200).unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    document
}

/// A 100 by 40 box at `(left, top)` of the page.
fn add(document: &Document, parent: &Element, tag: &str, left: u32, top: u32) -> Element {
    let element = Element::create(document, tag).unwrap();
    let style = format!(
        "position: fixed; left: {left}px; top: {top}px; width: 100px; height: 40px; \
         margin: 0; padding: 0; border: none"
    );
    element.set_attribute("style", &style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn record(element: &Element, name: &'static str, events: &[&'static str], log: &Log) {
    for event in events {
        let log = log.clone();
        element
            .on(event, move |event| {
                log.borrow_mut()
                    .push(format!("{name} {}", event.event_type));
            })
            .unwrap();
    }
}

/// Move the mouse, or hold or release its main button.
fn mouse(document: &Document, kind: PointerInputKind, x: f32, y: f32) {
    document
        .dispatch_pointer_input(PointerInput::mouse(kind, x, y))
        .unwrap();
}

#[test]
fn a_neighbour_is_entered_when_leaving_closes_the_hovered_content() {
    let document = document();
    let trigger = add(&document, &document.body(), "div", 0, 0);
    let card = add(&document, &trigger, "div", 0, 40);
    let neighbour = add(&document, &document.body(), "div", 100, 0);
    let log = Log::default();
    record(
        &neighbour,
        "neighbour",
        &[
            "pointerover",
            "pointerenter",
            "mouseover",
            "mouseenter",
            "pointermove",
            "mousemove",
        ],
        &log,
    );
    record(&trigger, "trigger", &["mouseleave"], &log);
    let open = card.clone();
    trigger
        .on("pointerleave", move |_| open.remove().unwrap())
        .unwrap();
    document.update_all().unwrap();

    mouse(&document, PointerInputKind::Move, 50.0, 60.0);
    mouse(&document, PointerInputKind::Move, 150.0, 20.0);
    let mut log = log.take();
    log.sort_unstable();
    assert_eq!(
        log,
        [
            "neighbour mouseenter",
            "neighbour mousemove",
            "neighbour mouseover",
            "neighbour pointerenter",
            "neighbour pointermove",
            "neighbour pointerover",
            "trigger mouseleave",
        ]
    );
}

#[test]
fn leaving_an_inner_element_may_destroy_the_outer_one() {
    let document = document();
    let outer = add(&document, &document.body(), "div", 0, 0);
    let inner = add(&document, &outer, "div", 0, 0);
    let neighbour = add(&document, &document.body(), "div", 100, 0);
    let log = Log::default();
    record(
        &neighbour,
        "neighbour",
        &["pointerenter", "mouseenter"],
        &log,
    );
    let gone = outer.clone();
    inner
        .on("pointerleave", move |_| gone.remove().unwrap())
        .unwrap();
    document.update_all().unwrap();

    mouse(&document, PointerInputKind::Move, 50.0, 20.0);
    mouse(&document, PointerInputKind::Move, 150.0, 20.0);
    assert_eq!(
        log.take(),
        ["neighbour pointerenter", "neighbour mouseenter"]
    );
}

#[test]
fn entering_an_outer_element_may_destroy_the_target() {
    let document = document();
    let outer = add(&document, &document.body(), "div", 0, 0);
    let inner = add(&document, &outer, "div", 0, 0);
    let log = Log::default();
    record(&outer, "outer", &["mouseenter"], &log);
    let gone = inner.clone();
    outer
        .on("pointerenter", move |_| {
            let _ = gone.remove();
        })
        .unwrap();
    document.update_all().unwrap();

    mouse(&document, PointerInputKind::Move, 50.0, 20.0);
    assert_eq!(log.take(), ["outer mouseenter"]);
}

#[test]
fn getting_the_capture_may_destroy_the_target() {
    let document = document();
    let handle = add(&document, &document.body(), "div", 0, 0);
    let capturing = handle.clone();
    handle
        .on("pointerdown", move |_| {
            capturing.set_pointer_capture(PointerId::MOUSE).unwrap();
        })
        .unwrap();
    let gone = handle.clone();
    handle
        .on("gotpointercapture", move |_| gone.remove().unwrap())
        .unwrap();
    document.update_all().unwrap();

    mouse(&document, PointerInputKind::Down, 50.0, 20.0);
    mouse(&document, PointerInputKind::Move, 60.0, 20.0);
    mouse(&document, PointerInputKind::Up, 60.0, 20.0);
    assert!(handle.is_connected().is_err());
}

/// Rows whose button removes its row, so that the next one moves up.
fn rows(document: &Document) -> Vec<Element> {
    let mut rows = Vec::new();
    for _ in 0..3 {
        let row = Element::create(document, "button").unwrap();
        row.set_attribute("style", "display: block; width: 100px; height: 40px")
            .unwrap();
        let gone = row.clone();
        row.on("click", move |_| gone.remove().unwrap()).unwrap();
        document.body().append_child(&row).unwrap();
        rows.push(row);
    }
    document.update_all().unwrap();
    rows
}

fn remaining(rows: &[Element]) -> usize {
    rows.iter().filter(|row| row.is_connected().is_ok()).count()
}

#[test]
fn a_double_click_removes_two_rows() {
    let document = document();
    let rows = rows(&document);
    for left in [2, 1] {
        mouse(&document, PointerInputKind::Down, 50.0, 20.0);
        mouse(&document, PointerInputKind::Up, 50.0, 20.0);
        document.update_all().unwrap();
        assert_eq!(remaining(&rows), left);
    }
}

#[test]
fn a_double_tap_removes_two_rows() {
    let document = document();
    let rows = rows(&document);
    for left in [2, 1] {
        for kind in [PointerInputKind::Down, PointerInputKind::Up] {
            let touch = PointerInput::touch(TOUCH, kind, 50.0, 20.0);
            document.dispatch_pointer_input(touch).unwrap();
        }
        document.update_all().unwrap();
        assert_eq!(remaining(&rows), left);
    }
}

#[test]
fn a_tap_whose_mouse_events_destroy_the_button_clicks_nothing() {
    for event in ["mouseenter", "mousemove", "mousedown", "mouseup"] {
        let document = document();
        let button = add(&document, &document.body(), "button", 0, 0);
        let log = Log::default();
        record(&button, "button", &["click"], &log);
        let gone = button.clone();
        button.on(event, move |_| gone.remove().unwrap()).unwrap();
        document.update_all().unwrap();
        for kind in [PointerInputKind::Down, PointerInputKind::Up] {
            document
                .dispatch_pointer_input(PointerInput::touch(TOUCH, kind, 50.0, 20.0))
                .unwrap_or_else(|error| panic!("{event}, {kind:?}: {error}"));
        }
        assert!(button.is_connected().is_err(), "{event}");
        assert_eq!(*log.borrow(), [""; 0], "{event}");
    }
}

#[test]
fn a_release_whose_target_is_destroyed_still_ends_the_press() {
    for kind in [PointerInputKind::Up, PointerInputKind::Cancel] {
        let document = document();
        let source = add(&document, &document.body(), "div", 0, 0);
        source.set_attribute("draggable", "true").unwrap();
        let log = Log::default();
        record(&source, "source", &["dragstart"], &log);
        document.update_all().unwrap();
        mouse(&document, PointerInputKind::Down, 50.0, 20.0);

        // Something appears under the pointer and goes when it is entered.
        let cover = add(&document, &document.body(), "div", 0, 0);
        let gone = cover.clone();
        cover
            .on("pointerenter", move |_| gone.remove().unwrap())
            .unwrap();
        document.update_all().unwrap();
        mouse(&document, kind, 50.0, 20.0);
        // No button is held any more, so this drags nothing.
        mouse(&document, PointerInputKind::Move, 90.0, 20.0);
        assert_eq!(*log.borrow(), [""; 0], "{kind:?}");
        assert!(cover.is_connected().is_err(), "{kind:?}");
    }
}
