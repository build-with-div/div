use super::start;

#[test]
fn taking_keyboard_focus_preserves_the_view_away_from_the_caret() {
    let (mut app, session) = start(&"line\n".repeat(100));
    let keys = app.by_id("keys");
    let scroller = app.by_id("scroller");
    keys.blur().unwrap();
    scroller.scroll_to(0.0, 800.0).unwrap();
    app.advance_frames(2, 16.0);
    let field = keys.bounding_rect().unwrap().unwrap();
    assert!(field.y + field.height <= scroller.bounding_rect().unwrap().unwrap().y);
    assert_eq!(scroller.scroll_top().unwrap(), 800.0);

    session.editor.focus().unwrap();
    app.advance_frames(2, 16.0);
    assert!(keys.has_focus().unwrap());
    assert_eq!(scroller.scroll_top().unwrap(), 800.0);
}
