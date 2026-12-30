use super::*;

mod task_tests;

// NVDA and Chrome for Testing 147 on Windows, run 52485209963.
#[cfg(windows)]
#[test]
fn control_right_reaches_the_mark_then_the_word() {
    let (mut app, _) = app("Buy *fresh* bread");
    let editor = app.by_id("editor");
    editor.focus().unwrap();
    app.press(Key::Home);
    for (key, at) in [
        (Key::ArrowRight, 4),
        (Key::ArrowRight, 5),
        (Key::ArrowLeft, 4),
    ] {
        app.press_with(Modifiers::CTRL, key);
        assert_eq!(editor.selection().unwrap(), Some((at, at)));
    }
}

#[test]
fn escape_releases_one_tab_in_either_direction() {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let (mut app, state) = app("line");
        let editor = app.by_id("editor");
        app.click(&editor);
        app.press(Key::Tab);
        assert_ne!(state.source.get(), "line");
        app.press(Key::Escape);
        app.press(Key::ArrowLeft);
        app.press(Key::Tab);
        assert!(editor.has_focus().unwrap());
        let before = state.source.get();
        app.press(Key::Escape);
        app.press_with(modifiers, Key::Tab);
        assert!(!editor.has_focus().unwrap());
        assert_eq!(state.source.get(), before);
    }
}

#[test]
fn editor_describes_the_exit_and_announces_messages() {
    let (app, _) = app("");
    let id = app
        .by_id("editor")
        .get_attribute("aria-describedby")
        .unwrap()
        .unwrap();
    let hint = app.by_id(&id).text_content().unwrap();
    assert!(hint.contains("Escape") && hint.contains("Shift+Tab"));
    // It is for screen readers only.
    let display = app.by_id(&id).computed_style().unwrap().display;
    assert_eq!(display, div::prelude::Display::None);
    let tree = app.document().accessibility_update().unwrap();
    let (_, editor) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Markdown text"))
        .unwrap();
    assert_eq!(editor.description(), Some(hint.as_str()));
    assert_eq!(editor.role(), div::AccessibilityRole::MultilineTextInput);
    assert_eq!(
        app.by_id("message")
            .get_attribute("role")
            .unwrap()
            .as_deref(),
        Some("status")
    );
}

#[test]
fn both_button_groups_report_their_selection() {
    let (mut app, _) = app("line");
    for (initial, next) in [
        ("panes-split", "panes-write"),
        ("theme-light", "theme-dark"),
    ] {
        let pressed = |button: Element| button.get_attribute("aria-pressed").unwrap();
        assert_eq!(pressed(app.by_id(initial)).as_deref(), Some("true"));
        assert_eq!(pressed(app.by_id(next)).as_deref(), Some("false"));
        app.click(&app.by_id(next));
        assert_eq!(pressed(app.by_id(initial)).as_deref(), Some("false"));
        assert_eq!(pressed(app.by_id(next)).as_deref(), Some("true"));
    }
}
