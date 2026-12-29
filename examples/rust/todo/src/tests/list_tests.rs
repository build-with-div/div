use super::*;

#[test]
fn list_count_and_placeholder_survive_an_addition() {
    let mut ui = ui();
    let title = ui.by_id("title");
    ui.click(&title);
    for size in [3, 4] {
        if size == 4 {
            ui.type_text("Rest");
            ui.press(Key::Enter);
        }
        let tree = ui.document().accessibility_update().unwrap();
        assert!(tree.nodes.iter().any(
            |(_, n)| n.role() == div::AccessibilityRole::List && n.size_of_set() == Some(size)
        ));
        if size == 3 {
            assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("New item")
                && n.placeholder() == Some("What needs doing?")));
        }
        assert!(title.has_focus().unwrap());
    }
}
