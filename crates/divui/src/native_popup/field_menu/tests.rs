use super::*;

fn selected() -> Availability {
    Availability {
        host: false,
        writable: true,
        password: false,
        selected: true,
        selectable: true,
        undo: false,
        redo: false,
        text: false,
        html: false,
    }
}

#[test]
fn initials_follow_localization_and_cycle_past_disabled_rows() {
    let items = FieldMenu::new()
        .label(Copy, "Kopieren")
        .label(Undo, "Korrigieren")
        .items(&selected());
    assert_eq!(next(&items, None, true, Some('k')), Some(3));
    assert_eq!(next(&items, Some(3), true, Some('K')), Some(3));
    assert_eq!(next(&items, Some(2), false, None), Some(6));
    assert_eq!(next(&items, Some(6), true, None), Some(2));
    assert_eq!(next(&items, None, true, Some('z')), None);
}

#[cfg(any(feature = "windows", feature = "macos", feature = "linux"))]
#[test]
fn accessible_click_cannot_choose_an_item_in_a_later_menu() {
    use crate::{AccessibilityPlatformAction, Key, KeyEventType};

    let doc = Document::new(400, 300).unwrap();
    let field = Element::create(&doc, "input").unwrap();
    doc.body().append_child(&field).unwrap();
    field.set_control_value("safe").unwrap();
    field.focus().unwrap();
    field.set_selection(0, 4).unwrap();
    let open = || {
        doc.dispatch_key(KeyEventType::Up, Key::ContextMenu, Modifiers::NONE, false)
            .unwrap();
        let tree = doc.accessibility_update().unwrap();
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Delete"))
            .unwrap();
        div_engine::AccessibilityActionRequest {
            action: AccessibilityPlatformAction::Click,
            target_node: *id,
            target_tree: tree.tree_id,
            data: None,
        }
    };
    let before = open();
    doc.dismiss_field_menu().unwrap();
    let after = open();
    assert!(!doc.field_menu_action(&before).unwrap());
    assert_eq!(field.control_value().unwrap().as_deref(), Some("safe"));
    assert!(doc.field_menu_action(&after).unwrap());
    assert_eq!(field.control_value().unwrap().as_deref(), Some(""));
}

#[test]
fn rich_clipboard_without_plain_text_and_protected_selection() {
    let mut state = selected();
    state.host = true;
    state.html = true;
    assert!(state.enabled(Paste));
    assert!(!state.enabled(PastePlain));
    state.host = false;
    state.password = true;
    assert!(!state.enabled(Copy));
    assert!(!state.enabled(Cut));
    assert!(state.enabled(Delete));
    state.writable = false;
    state.undo = true;
    assert!(!state.enabled(Undo));
    assert!(!state.enabled(Delete));
}
