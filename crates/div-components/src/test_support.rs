//! Helpers shared by the dialog family's tests.

use div::prelude::*;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

use crate::primitives::Key;
use crate::{with_theme, Theme};

pub(crate) fn page(width: i32, height: i32, build: impl FnOnce() -> ViewNode) -> Document {
    let document = Document::new(width, height).unwrap();
    with_document(&document, || {
        let view = with_theme(Theme::LIGHT, build);
        mount_view(&document.body(), view);
    });
    document.update_all().unwrap();
    document
}

pub(crate) fn child(element: &Element, index: usize) -> Element {
    let mut child = element.first_child().unwrap().expect("a child");
    for _ in 0..index {
        child = child.next_sibling().unwrap().expect("a next sibling");
    }
    child
}

pub(crate) fn last_child(element: &Element) -> Element {
    let mut child = element.first_child().unwrap().expect("a child");
    while let Some(next) = child.next_sibling().unwrap() {
        child = next;
    }
    child
}

pub(crate) fn click(document: &Document, element: &Element) {
    let rect = element.bounding_rect().unwrap().expect("a box");
    click_at(
        document,
        rect.x + rect.width / 2.0,
        rect.y + rect.height / 2.0,
    );
}

pub(crate) fn click_at(document: &Document, x: f32, y: f32) {
    for kind in [
        MouseEventType::Move,
        MouseEventType::Down,
        MouseEventType::Up,
    ] {
        document
            .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
            .unwrap();
    }
    document.update_all().unwrap();
}

pub(crate) fn press(document: &Document, name: &str) {
    let key = Key::from_text(name).unwrap();
    let (code, text) = (key.code(), key.text());
    document
        .dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
        .unwrap();
    document
        .dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
        .unwrap();
    document.update_all().unwrap();
}

pub(crate) fn focused(document: &Document) -> Element {
    document
        .focused_element()
        .unwrap()
        .expect("a focused element")
}

/// Let the open and close animations of [`crate::motion`] end (the
/// longest, the sheet's opening, takes 500 ms; 32 frames of 16 ms), so that a test reads the
/// state a user sees once they settle.
pub(crate) fn end_motion(document: &Document) {
    document.update_all().unwrap();
    // Frames, as the app runs them: they also run the frame callbacks that
    // keep a popup on its moving anchor.
    let start = document.get_time().unwrap();
    for frame in 1..=32 {
        document
            .begin_frame(start + 16.0 * f64::from(frame))
            .unwrap();
    }
}

pub(crate) fn is_open(content: &Element) -> bool {
    content.backdrop_style().unwrap().is_some()
}

/// The first element in `root`'s subtree (itself included), in tree order,
/// whose `data-slot` is `name`.
pub(crate) fn slot(root: &Element, name: &str) -> Option<Element> {
    if root.get_attribute("data-slot").unwrap().as_deref() == Some(name) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = slot(&node, name) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}
