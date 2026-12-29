//! The app through Div's public API.

use div::testing::TestApp;
use div::Modifiers;

use super::*;

#[path = "accessibility_tests.rs"]
mod accessibility;

fn app(text: &str) -> (TestApp, State) {
    let mut made = None;
    let app = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(|| {
        let state = State::new(Theme::Light);
        let view = application_view(state);
        state.load(text, None);
        made = Some(state);
        view
    });
    (app, made.unwrap())
}

fn children(element: &Element) -> Vec<Element> {
    let mut found = Vec::new();
    let mut child = element.first_child().unwrap();
    while let Some(at) = child {
        child = at.next_sibling().unwrap();
        found.push(at);
    }
    found
}

fn names(element: &Element) -> Vec<String> {
    children(element)
        .iter()
        .map(|child| child.local_name().unwrap().unwrap().to_string())
        .collect()
}

fn pixel(app: &TestApp, x: f64, y: f64) -> [u8; 3] {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let at = y as usize * bitmap.stride() + x as usize * 4;
    bitmap.pixels()[at..at + 3].try_into().unwrap()
}

#[test]
fn typing_changes_the_page_and_keeps_what_did_not_change() {
    let (mut app, state) = app("# One\n\ntwo\n");
    let page = app.by_id("page");
    assert_eq!(names(&page), ["h1", "p"]);
    let title = children(&page)[0].clone();
    app.click(&app.by_id("editor"));
    app.press_with(Modifiers::CTRL, Key::End);
    app.press(Key::Enter);
    app.type_text("- [ ] é");
    app.press(Key::Enter);
    assert_eq!(names(&page), ["h1", "p", "ul"]);
    assert!(children(&page)[0].is_same_node(&title).unwrap());
    // Enter went on with the list.
    assert_eq!(state.source.get(), "# One\n\ntwo\n\n- [ ] é\n- [ ] ");
    app.press(Key::Enter);
    assert_eq!(state.source.get(), "# One\n\ntwo\n\n- [ ] é\n");

    let input = children(&children(&children(&page)[2])[0])[0].clone();
    app.click(&input);
    assert!(
        state.source.get().contains("- [x] é"),
        "{}",
        state.source.get()
    );
    assert!(input.is_checked().unwrap());
    app.click(&input);
    assert!(state.source.get().contains("- [ ] é"));
    assert!(!input.is_checked().unwrap());
}

#[test]
fn keys_and_buttons_set_marks_and_undo_removes_them() {
    let (mut app, state) = app("word");
    app.click(&app.by_id("editor"));
    app.press_with(Modifiers::CTRL, Key::A);
    app.press_with(Modifiers::CTRL, Key::B);
    assert_eq!(state.source.get(), "**word**");
    app.click(&app.by_id("quote"));
    assert_eq!(state.source.get(), "> **word**");
    assert_eq!(names(&app.by_id("page")), ["blockquote"]);
    app.press_with(Modifiers::CTRL, Key::Z);
    assert_eq!(state.source.get(), "**word**");
    app.press_with(Modifiers::CTRL, Key::B);
    assert_eq!(state.source.get(), "word");
}

/// The style sheet reaches the page: a code block has its background and a
/// quote its bar, and a picture its own colours.
#[test]
fn the_page_is_drawn_in_its_styles() {
    let (mut app, _) = app("![](div.png)\n\n    code\n\n> quote\n");
    app.advance_frame(16.0);
    let parts = children(&app.by_id("page"));
    let rect = |element: &Element| element.bounding_rect().unwrap().unwrap();
    let picture = rect(&children(&parts[0])[0]);
    assert_eq!((picture.width, picture.height), (64.0, 64.0));
    let (code, quote) = (rect(&parts[1]), rect(&parts[2]));
    assert_eq!(
        pixel(&app, f64::from(code.x) + 100.0, f64::from(code.y) + 5.0),
        [0xf4, 0xf5, 0xf2]
    );
    assert_eq!(
        pixel(&app, f64::from(quote.x) + 2.0, f64::from(quote.y) + 5.0),
        [0xd8, 0xdb, 0xd6]
    );
}

#[test]
fn links_scroll_and_the_page_follows_the_text() {
    let mut text = String::from("[go](#last-one)\n\n");
    for number in 0..80 {
        text.push_str(&format!("Paragraph {number}\n\n"));
    }
    text.push_str("## Last one\n");
    let (mut app, _) = app(&text);
    let pane = app.by_id("reading");
    app.click(&app.by_text("go"));
    app.advance_frame(16.0);
    let end = f64::from(pane.scroll_height().unwrap() - pane.client_height().unwrap());
    assert!(pane.scroll_top().unwrap() > end - 100.0);

    let editor = app.by_id("editor");
    editor.scroll_to(0.0, 840.0).unwrap();
    app.advance_frame(16.0);
    app.advance_frame(16.0);
    // Line 40 is paragraph 19, at the top of both.
    let middle = app
        .by_text("Paragraph 19")
        .bounding_rect()
        .unwrap()
        .unwrap();
    let top = pane.bounding_rect().unwrap().unwrap().y;
    assert!((middle.y - top).abs() < 60.0, "{} and {top}", middle.y);
}

#[test]
fn unsaved_changes_are_asked_about() {
    let (mut app, state) = app("a");
    app.click(&app.by_id("editor"));
    app.type_text("b");
    let asks = |app: &TestApp| {
        let question = app.by_id("question");
        question.get_attribute("open").unwrap().is_some()
    };
    assert!(!asks(&app));
    app.click(&app.by_id("new"));
    assert!(asks(&app));
    app.click(&app.by_id("answer-cancel"));
    assert!(!asks(&app));
    assert!(state.source.get().contains('b'));
    app.click(&app.by_id("new"));
    app.click(&app.by_id("answer-discard"));
    assert_eq!(state.source.get(), "");
    assert!(names(&app.by_id("page")).is_empty());
}

#[test]
fn the_question_keeps_the_keyboard() {
    let (mut app, state) = app("a");
    app.click(&app.by_id("editor"));
    app.type_text("b");
    let text = state.source.get();
    // As the window's close button asks, with the focus in the text.
    let ask = |app: &mut TestApp| {
        state.pending.set(Some(crate::app::Pending::Close));
        app.run_ready_tasks();
        assert!(app.by_id("answer-save").has_focus().unwrap());
        app.type_text("lost");
        assert_eq!(state.source.get(), text, "the text behind stays");
    };
    ask(&mut app);
    app.press(Key::Escape);
    assert!(state.pending.get().is_none());
    assert!(app
        .by_id("question")
        .get_attribute("open")
        .unwrap()
        .is_none());
    assert!(app.by_id("editor").has_focus().unwrap());

    // From Save back to Cancel.
    ask(&mut app);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert!(app.by_id("answer-cancel").has_focus().unwrap());
    app.press(Key::Enter);
    assert!(state.pending.get().is_none());
    app.type_text("c");
    assert_ne!(state.source.get(), text, "the text has the keyboard again");
}
