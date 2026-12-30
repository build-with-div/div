use super::*;

#[test]
fn palette_trigger_and_dialog_are_named() {
    let (_app, document) = page("Command");
    let trigger = find(&document.body(), &|e| {
        e.local_name().unwrap().as_deref() == Some("button")
            && e.text_content().unwrap() == "Open the command palette"
    })
    .unwrap();
    click(&document, &trigger);
    end_motion(&document);
    let tree = document.accessibility_update().unwrap();
    let (_, dialog) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == div::AccessibilityRole::Dialog)
        .expect("open dialog");
    assert_eq!(dialog.label(), Some("Command Palette"));
    assert_eq!(dialog.description(), Some("Search for a command to run..."));
    assert_eq!(
        trigger.get_attribute("aria-haspopup").unwrap().as_deref(),
        Some("dialog")
    );
    assert_eq!(
        trigger.get_attribute("aria-expanded").unwrap().as_deref(),
        Some("true")
    );
}
