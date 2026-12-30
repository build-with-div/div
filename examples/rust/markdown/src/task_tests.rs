use super::*;

#[test]
fn orca_save_question_has_a_name() {
    let (mut app, state) = app("text");
    state.pending.set(Some(crate::app::Pending::Close));
    app.run_ready_tasks();
    app.by_role("alertdialog", "Save the changes to Untitled.md?");
}

#[test]
fn orca_task_names_include_formatted_text() {
    let (app, _) = app("- [ ] Bread\n- [x] **Good** cheese\n");
    let tree = app.document().accessibility_update().unwrap();
    let mut names: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == div::AccessibilityRole::CheckBox)
        .map(|(_, n)| n.label())
        .collect();
    names.sort();
    assert_eq!(names, vec![Some("Bread"), Some("Good cheese")]);
}
