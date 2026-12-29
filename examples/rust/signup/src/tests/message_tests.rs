use super::*;

#[test]
fn validation_messages_stay_stable_until_the_error_changes() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(560.0, 1400.0, 1.0).unwrap()).unwrap();
    app.mount(application_view).unwrap();
    let document = app.document().clone();
    let body = document.body();
    click(&document, &find(&body, "data-slot", "button").unwrap());
    let tree = document.accessibility_update().unwrap();
    let named = |name: &str| {
        tree.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .unwrap()
            .1
            .clone()
    };
    assert!(named("Email").invalid().is_some());
    assert_eq!(named("Send me news").role(), div::AccessibilityRole::Switch);
    assert!(named("Country").has_popup().is_some());
    for (field, first, rest, valid, message) in [
        (
            "email",
            "a",
            "da@",
            "example.com",
            "Please enter an email address.",
        ),
        (
            "password",
            "s",
            "hort",
            "123",
            "Please use at least 8 characters.",
        ),
    ] {
        let input = find(&body, "name", field).unwrap();
        let id = input.get_attribute("id").unwrap().unwrap();
        let alert = document
            .element_by_id(&format!("{id}-error"))
            .unwrap()
            .unwrap();
        assert_eq!(alert.text_content().unwrap(), "Please fill out this field.");
        type_in(&document, field, first);
        assert_eq!(alert.text_content().unwrap(), message);
        for c in rest.chars() {
            document.dispatch_text_input(&c.to_string()).unwrap();
            assert_eq!(alert.text_content().unwrap(), message);
        }
        document.dispatch_text_input(valid).unwrap();
        assert_eq!(alert.text_content().unwrap(), "");
    }
}
