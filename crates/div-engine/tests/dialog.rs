//! `<dialog>` and the top layer (`dialog.rs`, RFC 0015): the user agent
//! rules, the state methods, `:modal` and `:open`, inertness and the
//! focusing steps. `dialog_oracle.rs` replays pinned Chromium.

#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use div_dom::ElementTag;
use div_engine::{Engine, EngineError, NodeHandle, PointerEventKind, ScrollButtonDirection};
use div_geometry::ViewportMetrics;
use div_style::selector_parser::parse_selector_list;
use div_style::{Display, LengthValue, Overflow, Position, StyleProperty, StyleValue};

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(480.0, 400.0, 1.0).unwrap()).unwrap()
}

fn set(
    engine: &mut Engine,
    node: NodeHandle,
    property: StyleProperty,
    value: impl Into<StyleValue>,
) {
    engine.set_property(node, property, value.into()).unwrap();
}

fn sized(engine: &mut Engine, node: NodeHandle, width: f32, height: f32) {
    set(engine, node, StyleProperty::Width, LengthValue::px(width));
    set(engine, node, StyleProperty::Height, LengthValue::px(height));
}

fn dialog(engine: &mut Engine) -> NodeHandle {
    let root = engine.root();
    let dialog = engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    engine.append_child(root, dialog).unwrap();
    dialog
}

fn button(engine: &mut Engine, parent: NodeHandle) -> NodeHandle {
    let button = engine.create_native_element(ElementTag::Button).unwrap();
    sized(engine, button, 60.0, 24.0);
    engine.append_child(parent, button).unwrap();
    button
}

fn matches(engine: &Engine, node: NodeHandle, selector: &str) -> bool {
    let list = parse_selector_list(selector, None).unwrap();
    engine.matches_selector_list(node, &list).unwrap()
}

#[test]
fn the_user_agent_rules_hide_a_closed_dialog_and_center_a_modal_one() {
    let mut engine = engine();
    let dialog = dialog(&mut engine);
    let content = engine.create_native_element(ElementTag::Div).unwrap();
    set(&mut engine, content, StyleProperty::Display, Display::Block);
    sized(&mut engine, content, 100.0, 40.0);
    engine.append_child(dialog, content).unwrap();
    engine.update().unwrap();
    assert_eq!(
        engine.computed_style(dialog).unwrap().display,
        Display::None
    );

    engine.show_dialog(dialog).unwrap();
    engine.update().unwrap();
    let style = engine.computed_style(dialog).unwrap();
    assert_eq!(style.display, Display::Block);
    assert_eq!(style.position, Position::Absolute);

    engine.close_dialog(dialog, None).unwrap();
    engine.show_modal(dialog).unwrap();
    engine.update().unwrap();
    assert_eq!(
        engine.computed_style(dialog).unwrap().position,
        Position::Fixed
    );
    // 100x40 content, 1em (16px) padding and 3px (medium) borders, centered
    // in the 480x400 viewport.
    let bounds = engine.bounds(dialog).unwrap().unwrap();
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (171.0, 161.0, 138.0, 78.0)
    );
}

#[test]
fn show_modal_opens_a_modal_dialog_in_the_top_layer() {
    let mut engine = engine();
    let first = dialog(&mut engine);
    let second = dialog(&mut engine);
    assert!(!matches(&engine, first, ":open"));
    engine.show_modal(first).unwrap();
    engine.show_modal(second).unwrap();
    assert_eq!(engine.top_layer(), &[first, second]);
    assert_eq!(engine.active_modal_dialog(), Some(second));
    assert!(matches(&engine, first, "dialog:modal:open"));
    assert!(
        engine.is_inert(first),
        "the lower dialog is outside the topmost"
    );
    assert!(!engine.is_inert(second));

    assert!(engine.close_dialog(second, Some("done")).unwrap());
    assert_eq!(engine.dialog_return_value(second).unwrap(), "done");
    assert!(!matches(&engine, second, ":modal"));
    assert!(!matches(&engine, second, ":open"));
    assert_eq!(engine.top_layer(), &[first]);
    // Closing a closed dialog does nothing.
    assert!(!engine.close_dialog(second, Some("again")).unwrap());
    assert_eq!(engine.dialog_return_value(second).unwrap(), "done");
}

#[test]
fn the_invalid_state_cases_fail_as_blink_does() {
    let mut engine = engine();
    let dialog = dialog(&mut engine);
    engine.show_dialog(dialog).unwrap();
    assert!(matches!(
        engine.show_modal(dialog),
        Err(EngineError::InvalidState(_))
    ));
    // Showing an open non-modal dialog again does nothing.
    engine.show_dialog(dialog).unwrap();
    engine.close_dialog(dialog, None).unwrap();
    engine.show_modal(dialog).unwrap();
    assert!(matches!(
        engine.show_dialog(dialog),
        Err(EngineError::InvalidState(_))
    ));
    engine.show_modal(dialog).unwrap();

    let detached = engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    assert!(matches!(
        engine.show_modal(detached),
        Err(EngineError::InvalidState(_))
    ));
    let div = engine.create_native_element(ElementTag::Div).unwrap();
    assert!(matches!(
        engine.show_modal(div),
        Err(EngineError::InvalidInput("not a dialog"))
    ));
}

#[test]
fn removing_open_keeps_the_dialog_modal_and_removal_ends_it() {
    let mut engine = engine();
    let dialog = dialog(&mut engine);
    let inside = button(&mut engine, dialog);
    engine.show_modal(dialog).unwrap();
    engine.remove_attribute(dialog, "open").unwrap();
    assert!(matches(&engine, dialog, ":modal"));
    assert!(!matches(&engine, dialog, ":open"));
    assert_eq!(engine.active_modal_dialog(), Some(dialog));
    // `close()` sees a closed dialog and does nothing.
    assert!(!engine.close_dialog(dialog, None).unwrap());
    assert_eq!(engine.active_modal_dialog(), Some(dialog));

    engine.detach(dialog).unwrap();
    assert_eq!(engine.active_modal_dialog(), None);
    assert!(!engine.is_modal_dialog(dialog).unwrap());
    let _ = inside;
}

/// `root > (ancestor > dialog > button), other, outside`.
#[derive(Clone, Copy)]
struct MovePage {
    root: NodeHandle,
    ancestor: NodeHandle,
    dialog: NodeHandle,
    other: NodeHandle,
    outside: NodeHandle,
}

fn move_page(engine: &mut Engine) -> MovePage {
    let root = engine.root();
    let ancestor = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(root, ancestor).unwrap();
    let dialog = engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    engine.append_child(ancestor, dialog).unwrap();
    button(engine, dialog);
    let other = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(root, other).unwrap();
    let outside = button(engine, root);
    MovePage {
        root,
        ancestor,
        dialog,
        other,
        outside,
    }
}

// The expectations below are pinned Chromium 147's. Chromium also clears
// focus inside a moved subtree; that is a separate engine gap, so these tests
// do not assert focus.
#[test]
fn moving_a_modal_dialog_or_an_ancestor_ends_modality_and_keeps_it_open() {
    type Move = fn(&mut Engine, MovePage);
    let moves: [(&str, Move); 5] = [
        ("append", |engine, page| {
            engine.append_or_move_child(page.root, page.dialog).unwrap();
        }),
        ("insertBefore", |engine, page| {
            engine
                .insert_before(page.root, page.dialog, page.other)
                .unwrap();
        }),
        ("insertBefore an ancestor", |engine, page| {
            engine
                .insert_before(page.root, page.ancestor, page.outside)
                .unwrap();
        }),
        ("append an ancestor", |engine, page| {
            engine
                .append_or_move_child(page.root, page.ancestor)
                .unwrap();
        }),
        ("append to the same parent", |engine, page| {
            engine
                .append_or_move_child(page.ancestor, page.dialog)
                .unwrap();
        }),
    ];
    for (name, apply) in moves {
        let mut engine = engine();
        let page = move_page(&mut engine);
        engine.show_modal(page.dialog).unwrap();
        assert!(engine.is_inert(page.outside), "{name}");

        apply(&mut engine, page);
        assert!(!matches(&engine, page.dialog, ":modal"), "{name}");
        assert!(matches(&engine, page.dialog, ":open"), "{name}");
        assert_eq!(engine.active_modal_dialog(), None, "{name}");
        assert!(!engine.is_inert(page.outside), "{name}");
        engine.update().unwrap();
        assert_eq!(
            engine.computed_style(page.dialog).unwrap().position,
            Position::Absolute,
            "{name}"
        );
        // It is now an open non-modal dialog.
        assert!(
            matches!(
                engine.show_modal(page.dialog),
                Err(EngineError::InvalidState(_))
            ),
            "{name}"
        );
        assert!(engine.close_dialog(page.dialog, None).unwrap(), "{name}");
        assert!(!matches(&engine, page.dialog, ":open"), "{name}");
    }
}

#[test]
fn a_move_only_ends_the_modality_of_dialogs_in_the_moved_subtree() {
    // An unrelated node.
    let mut unrelated = engine();
    let page = move_page(&mut unrelated);
    unrelated.show_modal(page.dialog).unwrap();
    unrelated
        .append_or_move_child(page.root, page.other)
        .unwrap();
    assert!(matches(&unrelated, page.dialog, ":modal"));
    assert!(unrelated.is_inert(page.outside));

    // The top of two modal dialogs: the lower one becomes the active one.
    let mut top = engine();
    let page = move_page(&mut top);
    let second = dialog(&mut top);
    top.show_modal(page.dialog).unwrap();
    top.show_modal(second).unwrap();
    top.append_or_move_child(page.root, second).unwrap();
    assert!(!matches(&top, second, ":modal"));
    assert_eq!(top.top_layer(), &[page.dialog]);
    assert!(top.is_inert(page.outside));

    // The lower of two: the top one stays active.
    let mut lower = engine();
    let page = move_page(&mut lower);
    let second = dialog(&mut lower);
    lower.show_modal(page.dialog).unwrap();
    lower.show_modal(second).unwrap();
    lower.append_or_move_child(page.root, page.dialog).unwrap();
    assert!(!matches(&lower, page.dialog, ":modal"));
    assert_eq!(lower.top_layer(), &[second]);
    assert!(lower.is_inert(page.outside));
}

#[test]
fn inert_content_cannot_take_focus_or_pointer_input() {
    let mut engine = engine();
    let root = engine.root();
    let outside = button(&mut engine, root);
    let dialog = dialog(&mut engine);
    let inside = button(&mut engine, dialog);
    engine.update().unwrap();
    engine.focus(outside).unwrap();

    engine.show_modal(dialog).unwrap();
    assert_eq!(engine.focused(), Some(inside));
    assert!(engine.is_inert(outside));
    assert_eq!(engine.focus(outside), Err(EngineError::NotFocusable));
    assert_eq!(engine.focused(), Some(inside));
    // The outside button is at the top left; a press there does not hit it.
    let update = engine
        .pointer_event(1, PointerEventKind::Down, 10.0, 10.0)
        .unwrap();
    assert_ne!(update.target, Some(outside));
    engine
        .pointer_event(1, PointerEventKind::Up, 10.0, 10.0)
        .unwrap();
    // Tab stays in the dialog.
    assert_eq!(engine.next_focus_target(1).unwrap(), Some(inside));

    engine.close_dialog(dialog, None).unwrap();
    assert_eq!(engine.focused(), Some(outside), "focus goes back");
    assert!(!engine.is_inert(outside));
}

/// A scroll button is a box beside its scroller, and still generated by it
/// (CSS Overflow 5, "::scroll-button()"): it and what is in it are inert only
/// when the scroller is.
#[test]
fn a_scroll_button_and_its_content_are_inert_with_their_scroller() {
    let mut engine = engine();
    let root = engine.root();
    let scroller = engine.create_native_element(ElementTag::Div).unwrap();
    sized(&mut engine, scroller, 80.0, 60.0);
    set(
        &mut engine,
        scroller,
        StyleProperty::Overflow,
        Overflow::Scroll,
    );
    engine.append_child(root, scroller).unwrap();
    let content = engine.create_native_element(ElementTag::Div).unwrap();
    sized(&mut engine, content, 160.0, 120.0);
    engine.append_child(scroller, content).unwrap();
    let scroll_button = engine
        .create_scroll_button(scroller, ScrollButtonDirection::Down)
        .unwrap();
    sized(&mut engine, scroll_button, 24.0, 20.0);
    let label = engine.create_native_element(ElementTag::Div).unwrap();
    sized(&mut engine, label, 12.0, 6.0);
    engine.append_child(scroll_button, label).unwrap();

    engine.set_modal_root(Some(scroller)).unwrap();
    engine.update().unwrap();
    assert!(!engine.is_inert(scroll_button));
    assert!(!engine.is_inert(label));
    let label_box = engine.bounds(label).unwrap().unwrap();
    let (x, y) = (label_box.x + 2.0, label_box.y + 2.0);
    assert_eq!(engine.hit_test(x, y).unwrap(), Some(label));

    engine.set_attribute(scroller, "inert", "").unwrap();
    engine.update().unwrap();
    assert!(engine.is_inert(scroll_button));
    assert!(engine.is_inert(label));
    assert_ne!(engine.hit_test(x, y).unwrap(), Some(label));
}

#[test]
fn the_focusing_steps_prefer_autofocus_skip_nested_dialogs_and_fall_back_to_the_dialog() {
    let mut engine = engine();
    let outer = dialog(&mut engine);
    let first = button(&mut engine, outer);
    let autofocus = button(&mut engine, outer);
    engine.set_attribute(autofocus, "autofocus", "").unwrap();
    engine.show_modal(outer).unwrap();
    assert_eq!(engine.focused(), Some(autofocus));
    engine.close_dialog(outer, None).unwrap();
    engine.remove_attribute(autofocus, "autofocus").unwrap();
    engine.show_modal(outer).unwrap();
    assert_eq!(engine.focused(), Some(first));
    engine.close_dialog(outer, None).unwrap();

    // An open nested dialog is focusable itself, but the steps do not look
    // inside it, so its autofocus button does not win (Blink's
    // `SetFocusForDialogLegacy` skips the children of nested dialogs).
    let host = dialog(&mut engine);
    let nested = engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    engine.append_child(host, nested).unwrap();
    engine.set_attribute(nested, "open", "").unwrap();
    let in_nested = button(&mut engine, nested);
    engine.set_attribute(in_nested, "autofocus", "").unwrap();
    button(&mut engine, host);
    engine.show_modal(host).unwrap();
    assert_eq!(engine.focused(), Some(nested));
    engine.close_dialog(host, None).unwrap();

    let empty = dialog(&mut engine);
    engine.show_modal(empty).unwrap();
    assert_eq!(engine.focused(), Some(empty));
    // A dialog without `tabindex` is not in the sequential order.
    assert_eq!(engine.next_focus_target(1).unwrap(), None);
}
