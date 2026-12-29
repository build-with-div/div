use super::*;
use div::testing::TestApp;

#[test]
fn accessibility_of_tools_and_colors() {
    let mut app = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
        .mount(|| application_view(Rc::new(RefCell::new(Board::default()))));
    for (old, next) in [
        (
            app.by_id(Tool::Rectangle.id()),
            app.by_id(Tool::Select.id()),
        ),
        (app.by_role("button", "Black"), app.by_role("button", "Red")),
    ] {
        assert_eq!(
            old.get_attribute("aria-pressed").unwrap().as_deref(),
            Some("true")
        );
        app.click(&next);
        assert_eq!(
            old.get_attribute("aria-pressed").unwrap().as_deref(),
            Some("false")
        );
        assert_eq!(
            next.get_attribute("aria-pressed").unwrap().as_deref(),
            Some("true")
        );
    }
}
