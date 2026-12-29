use super::*;

#[test]
fn orca_focus_returns_to_the_opener_and_back_into_the_dialog() {
    let (_app, document) = page("Dialog");
    let trigger = first_slot(&document.body(), "dialog-trigger").unwrap();
    trigger.focus().unwrap();
    let start = document.accessibility_update().unwrap();
    assert_ne!(start.focus, start.tree.unwrap().root);
    for _ in 0..2 {
        key(&document, div::Key::Space);
        end_motion(&document);
        let opened = document.accessibility_update().unwrap();
        assert!(opened
            .nodes
            .iter()
            .any(|(id, node)| *id == opened.focus && node.label() == Some("Name")));
        key(&document, div::Key::Tab);
        let next = document.accessibility_update().unwrap();
        assert_ne!(next.focus, opened.focus);
        key(&document, div::Key::Escape);
        end_motion(&document);
        let closed = document.accessibility_update().unwrap();
        assert_eq!(closed.focus, start.focus);
        assert!(closed
            .nodes
            .iter()
            .any(|(id, node)| *id == closed.focus && node.label() == Some("Edit profile")));
    }
}

#[test]
fn orca_theme_selects_have_a_name_apart_from_the_value() {
    let (_app, document) = page("Select");
    let tree = document.accessibility_update().unwrap();
    let names: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == div::AccessibilityRole::ComboBox)
        .map(|(_, n)| n.label())
        .collect();
    assert_eq!(names, vec![Some("Theme"); 5]);
}
