//! Public layout controls operated by native keyboard events.
use div::prelude::*;
use div::{KeyEventType, Modifiers};

#[path = "../../../examples/rust/components-gallery/src/resizable.rs"]
mod resizable_gallery;
/// An 80px port over 240px of content.
fn activity() -> ViewNode {
    use div_components::*;
    view! { <ScrollArea label="Activity" css={&[("width", "180px"), ("height", "80px")]}>
        <div style:height="240px">"Earlier activity"</div>
    </ScrollArea> }
}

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
    let doc = page(activity);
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
    assert_eq!(port.scroll_top().unwrap(), 0.0);
    press(&doc, div_components::primitives::Key::End);
    for frame in 1..=30 {
        doc.begin_frame(f64::from(frame) * 16.0).unwrap();
    }
    assert_eq!(port.scroll_top().unwrap(), 160.0);
    press(&doc, div_components::primitives::Key::Home);
    for frame in 31..=60 {
        doc.begin_frame(f64::from(frame) * 16.0).unwrap();
    }
    assert_eq!(port.scroll_top().unwrap(), 0.0);
}

#[test]
fn scroll_area_thumb_drag_uses_the_native_scroll_port() {
    // CSSOM View scrollTop is clamped to the overflow extent. Drag beyond the
    // end of the track to also prove that the thumb holds pointer capture.
    use div::{PointerInput, PointerInputKind};
    let doc = page(activity);
    let area = doc.body().first_child().unwrap().unwrap();
    let port = area.first_child().unwrap().unwrap();
    let track = port.next_sibling().unwrap().unwrap();
    port.focus().unwrap();
    doc.begin_frame(16.0).unwrap();
    let thumb = track
        .first_child()
        .unwrap()
        .unwrap()
        .bounding_rect()
        .unwrap()
        .unwrap();
    let x = thumb.x + thumb.width / 2.0;
    let y = thumb.y + thumb.height / 2.0;
    for (kind, x, y) in [
        (PointerInputKind::Move, x, y),
        (PointerInputKind::Down, x, y),
        (PointerInputKind::Move, x + 50.0, y + 300.0),
        (PointerInputKind::Up, x + 50.0, y + 300.0),
    ] {
        doc.dispatch_pointer_input(PointerInput::mouse(kind, x, y))
            .unwrap();
    }
    assert_eq!(port.scroll_top().unwrap(), 160.0);
    // A finger on the bar drags the thumb and doesn't pan the port.
    for (kind, y) in [
        (PointerInputKind::Down, y + 53.0),
        (PointerInputKind::Move, y + 30.0),
        (PointerInputKind::Move, y - 100.0),
        (PointerInputKind::Up, y - 100.0),
    ] {
        doc.dispatch_pointer_input(PointerInput::touch(div::PointerId(7), kind, x, y))
            .unwrap();
    }
    assert_eq!(port.scroll_top().unwrap(), 0.0);
}

#[test]
fn a_finger_moves_a_slider_thumb() {
    use div::{PointerInput, PointerInputKind};
    let doc = page(|| {
        use div_components::primitives::slider::{SliderOptions, SliderState};
        use div_components::*;
        let state = SliderState::new(SliderOptions {
            default_value: vec![50.0],
            ..Default::default()
        });
        view! { <Slider state={state} labels={vec!["Volume".into()]} /> }
    });
    let root = doc.body().first_child().unwrap().unwrap();
    let thumb = root.first_child().unwrap().unwrap().next_sibling();
    let thumb = thumb.unwrap().unwrap();
    let bounds = thumb.bounding_rect().unwrap().unwrap();
    let (x, y) = (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    let mut values = Vec::new();
    for (kind, x) in [
        (PointerInputKind::Down, x),
        (PointerInputKind::Move, x + 40.0),
        (PointerInputKind::Move, x + 80.0),
        (PointerInputKind::Move, x + 1000.0),
        (PointerInputKind::Up, x + 1000.0),
    ] {
        doc.dispatch_pointer_input(PointerInput::touch(div::PointerId(7), kind, x, y))
            .unwrap();
        let value = thumb.get_attribute("aria-valuenow").unwrap().unwrap();
        values.push(value.parse::<f64>().unwrap());
    }
    // A pan would have ended the drag at the first movement.
    assert!(values.is_sorted() && values[2] > values[1], "{values:?}");
    assert_eq!(values[4], 100.0);
}
