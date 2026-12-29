use super::*;

#[test]
fn profile_panel_is_a_named_tab_panel() {
    let folder = Folder::new("");
    let app = folder.open();
    let tree = app.document().accessibility_update().unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.role() == div::AccessibilityRole::TabPanel
                && n.label() == Some("Profile"))
    );
}
