//! Public layout controls operated by native keyboard events.
use div::prelude::*;
use div::{KeyEventType, Modifiers};

#[path = "../../../examples/rust/components-gallery/src/resizable.rs"]
mod resizable_gallery;
#[path = "../../../examples/rust/components-gallery/src/scroll_area.rs"]
mod scroll_gallery;

fn page(build: impl FnOnce() -> ViewNode) -> Document {
    let doc = Document::new(320, 240).unwrap();
    doc.set_style_preset(div_components::PRESET).unwrap();
    with_document(&doc, || mount_view(&doc.body(), build()));
    doc.update_all().unwrap();
    doc
}

fn press(doc: &Document, key: div_components::primitives::Key) {
    let (code, text) = (key.code(), key.text());
    doc.dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
        .unwrap();
    doc.dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
        .unwrap();
    doc.update_all().unwrap();
}

#[test]
fn splitter_moves_and_restores_a_collapsible_panel() {
    // WAI-ARIA APG Window Splitter: arrows move toward the edge; Enter toggles the primary pane.
    use div_components::primitives::Key::*;
    let doc = page(resizable_gallery::section);
    let group = doc
        .body()
        .first_child()
        .unwrap()
        .unwrap()
        .first_child()
        .unwrap()
        .unwrap();
    let panel = group.first_child().unwrap().unwrap();
    let handle = panel.next_sibling().unwrap().unwrap();
    assert_eq!(
        handle.get_attribute("aria-controls").unwrap(),
        panel.get_attribute("id").unwrap()
    );
    let value = || handle.get_attribute("aria-valuenow").unwrap().unwrap();
    assert_eq!(value(), "50");
    let initial_width = panel.bounding_rect().unwrap().unwrap().width;
    handle.focus().unwrap();
    press(&doc, ArrowRight);
    assert_eq!(value(), "52");
    assert!(panel.bounding_rect().unwrap().unwrap().width > initial_width);
    press(&doc, Enter);
    assert_eq!(value(), "0");
    assert!(panel.bounding_rect().unwrap().is_none());
    press(&doc, Enter);
    assert_eq!(value(), "52");
    assert!(panel.bounding_rect().unwrap().unwrap().width > initial_width);
}

#[test]
fn scroll_area_keeps_native_scroll_geometry() {
    // CSS Overflow §3.1: overflow auto creates a scroll container; CSSOM View scrollTop clamps.
    let doc = page(scroll_gallery::section);
    let area = doc.body().first_child().unwrap().unwrap();
    let port = area.first_child().unwrap().unwrap();
    assert_eq!(
        port.get_attribute("aria-label").unwrap().as_deref(),
        Some("Activity")
    );
    port.focus().unwrap();
    assert_eq!(
        (port.client_height().unwrap(), port.scroll_height().unwrap()),
        (80, 240)
    );
    port.scroll_to(0.0, 500.0).unwrap();
    assert_eq!(port.scroll_top().unwrap(), 160.0);
}
