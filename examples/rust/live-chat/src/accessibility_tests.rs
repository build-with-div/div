use super::*;
use div::testing::TestApp;

#[test]
fn connection_status_and_new_messages_are_live() {
    let ui = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
        .mount(|| chat_view(Chat::new(), String::new(), "Ada".into()));
    let list = ui.by_role("list", "Messages");
    assert_eq!(
        list.get_attribute("aria-live").unwrap().as_deref(),
        Some("polite")
    );
    assert_eq!(
        list.get_attribute("aria-relevant").unwrap().as_deref(),
        Some("additions")
    );
    assert_eq!(
        ui.by_id("status").get_attribute("role").unwrap().as_deref(),
        Some("status")
    );
}
