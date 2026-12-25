//! Headless interaction with the public navigation components.
use div::prelude::*;
use div::{KeyEventType, Modifiers};
use div_components::primitives::Key;

#[path = "../../../examples/rust/components-gallery/src/navigation_menu.rs"]
mod menu_gallery;

fn page(width: i32, build: impl FnOnce() -> ViewNode) -> Document {
    let doc = Document::new(width, 300).unwrap();
    doc.set_style_preset(div_components::PRESET).unwrap();
    with_document(&doc, || mount_view(&doc.body(), build()));
    doc.update_all().unwrap();
    doc
}

fn child(parent: &Element, index: usize) -> Element {
    let mut current = parent.first_child().unwrap().unwrap();
    for _ in 0..index {
        current = current.next_sibling().unwrap().unwrap();
    }
    current
}

fn press(doc: &Document, key: Key) {
    let (code, text) = (key.code(), key.text());
    doc.dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
        .unwrap();
    doc.dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
        .unwrap();
    doc.update_all().unwrap();
}

fn attr(node: &Element, name: &str) -> Option<String> {
    node.get_attribute(name).unwrap()
}

#[test]
fn disclosure_navigation_enters_panel_and_escape_restores_focus() {
    // APG Disclosure Navigation Menu Example, including optional arrow keys.
    let doc = page(600, menu_gallery::section);
    let nav = child(&doc.body(), 0);
    let list = child(&nav, 0);
    let item = child(&list, 0);
    let trigger = child(&item, 0);
    let panel = child(&item, 1);
    let expanded = || attr(&trigger, "aria-expanded");
    assert_eq!(expanded().as_deref(), Some("false"));
    assert_eq!(attr(&trigger, "aria-controls"), attr(&panel, "id"));
    trigger.focus().unwrap();
    press(&doc, Key::ArrowDown);
    assert_eq!(expanded().as_deref(), Some("true"));
    assert_eq!(
        attr(&doc.focused_element().unwrap().unwrap(), "href").as_deref(),
        Some("#editor")
    );
    press(&doc, Key::ArrowDown);
    assert_eq!(
        attr(&doc.focused_element().unwrap().unwrap(), "href").as_deref(),
        Some("#dashboard")
    );
    press(&doc, Key::Escape);
    assert_eq!(expanded().as_deref(), Some("false"));
    assert_eq!(
        attr(&doc.focused_element().unwrap().unwrap(), "id"),
        attr(&trigger, "id")
    );
}

#[path = "../../../examples/rust/components-gallery/src/sidebar.rs"]
mod sidebar_gallery;

#[test]
fn sidebar_desktop_trigger_collapses_and_restores_the_panel() {
    // WAI-ARIA APG Disclosure Pattern: Enter toggles expanded and controls the panel.
    let doc = page(900, sidebar_gallery::section);
    let root = child(&doc.body(), 0);
    let panel = child(&child(&root, 0), 1);
    let trigger = child(&child(&root, 1), 0);
    assert_eq!(attr(&trigger, "aria-controls"), attr(&panel, "id"));
    assert!(panel.bounding_rect().unwrap().is_some());
    trigger.focus().unwrap();
    press(&doc, Key::Enter);
    assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("false"));
    assert!(panel.bounding_rect().unwrap().is_none());
    press(&doc, Key::Space);
    assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("true"));
    assert!(panel.bounding_rect().unwrap().is_some());
}

#[test]
fn sidebar_narrow_drawer_is_modal_and_escape_returns_focus() {
    // HTML modal dialog; WAI-ARIA APG Dialog (Modal) Escape and focus restoration.
    let doc = page(420, sidebar_gallery::section);
    let root = child(&doc.body(), 0);
    let drawer = child(&child(&root, 0), 0);
    let trigger = child(&child(&root, 1), 0);
    assert_eq!(attr(&trigger, "aria-haspopup").as_deref(), Some("dialog"));
    assert_eq!(attr(&trigger, "aria-controls"), attr(&drawer, "id"));
    assert!(drawer.backdrop_style().unwrap().is_none());
    trigger.focus().unwrap();
    press(&doc, Key::Enter);
    assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("true"));
    assert!(drawer.backdrop_style().unwrap().is_some());
    assert!(drawer
        .contains(&doc.focused_element().unwrap().unwrap())
        .unwrap());
    press(&doc, Key::Escape);
    assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("false"));
    assert!(drawer.backdrop_style().unwrap().is_none());
    assert_eq!(
        attr(&doc.focused_element().unwrap().unwrap(), "data-slot").as_deref(),
        Some("sidebar-trigger")
    );
}

#[test]
fn sidebar_breakpoint_keeps_the_same_panel_and_closes_the_modal_on_desktop() {
    // CSS Media Queries §5.1 (viewport width); HTML dialog closing after a layout change.
    let doc = page(420, sidebar_gallery::section);
    let root = child(&doc.body(), 0);
    let host = child(&root, 0);
    let drawer = child(&host, 0);
    let panel = child(&drawer, 1);
    let trigger = child(&child(&root, 1), 0);
    trigger.focus().unwrap();
    press(&doc, Key::Enter);
    assert!(drawer.backdrop_style().unwrap().is_some());
    doc.set_viewport(div::ViewportMetrics::from_logical_size(900.0, 300.0, 1.0).unwrap())
        .unwrap();
    doc.begin_frame(16.0).unwrap();
    doc.update_all().unwrap();
    assert!(host.contains(&panel).unwrap());
    assert!(!drawer.contains(&panel).unwrap());
    assert!(drawer.backdrop_style().unwrap().is_none());
    assert_eq!(attr(&trigger, "aria-controls"), attr(&panel, "id"));
    assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("true"));
}
