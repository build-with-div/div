use super::*;

#[test]
fn orca_first_tab_moves_tree_focus_to_the_named_filter() {
    let (mut app, _) = open();
    let start = app.document().accessibility_update().unwrap();
    app.press(Key::Tab);
    let first = app.document().accessibility_update().unwrap();
    assert_ne!(first.focus, start.focus);
    assert!(start
        .nodes
        .iter()
        .chain(&first.nodes)
        .any(|(id, node)| *id == first.focus && node.label() == Some("Filter lines")));
    app.press(Key::Tab);
    let second = app.document().accessibility_update().unwrap();
    assert!(second.focus != first.focus);
    assert!(start
        .nodes
        .iter()
        .chain(&second.nodes)
        .any(|(id, node)| *id == second.focus
            && node.role() == div::AccessibilityRole::ComboBox
            && node.value() == Some("DEBUG")));
}
