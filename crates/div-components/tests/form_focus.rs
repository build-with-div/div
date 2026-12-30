use div::prelude::*;
use div::testing::TestApp;
use div_components::{
    Field, FieldError, FieldErrorProps, FieldProps, Form, FormProps, FormState, Input, InputProps,
};

#[test]
fn rejected_form_reveals_first_invalid_field_after_its_message_appears() {
    for initial_scroll in [0.0, 480.0] {
        let state = FormState::new(|_| panic!("invalid form submitted"));
        let form = state.clone();
        let app = TestApp::new(LogicalSize::new(280.0, 120.0)).mount(move || {
            view! {
                <div id="scroller" style:height="96px" style:overflow="auto">
                    <Form state={form}>
                        <div style:height="240px" />
                        <Field name="first">
                            <FieldError />
                            <Input input_type={"text"} id="first" required={true} />
                        </Field>
                        <Field name="second">
                            <Input input_type={"text"} id="second" required={true} />
                            <FieldError />
                        </Field>
                        <div style:height="400px" />
                    </Form>
                </div>
            }
        });
        let scroller = app.find_id("scroller").unwrap();
        let first = app.find_id("first").unwrap();
        scroller.scroll_to(0.0, initial_scroll).unwrap();
        assert_eq!(scroller.scroll_top().unwrap(), initial_scroll);
        let viewport = scroller.bounding_rect().unwrap().unwrap();
        let before = first.bounding_rect().unwrap().unwrap();
        if initial_scroll == 0.0 {
            assert!(before.y >= viewport.y + viewport.height);
        } else {
            assert!(before.y + before.height <= viewport.y);
        }

        state.submit().unwrap();

        assert!(first.has_focus().unwrap());
        assert_eq!(
            first.get_attribute("aria-invalid").unwrap().as_deref(),
            Some("true")
        );
        assert!(app.find_text("Please fill out this field.").is_some());
        let after = first.bounding_rect().unwrap().unwrap();
        let scroll = scroller.scroll_top().unwrap();
        assert!(f64::from(after.y) + scroll > f64::from(before.y) + initial_scroll);
        assert_eq!(
            after.y + after.height / 2.0,
            viewport.y + viewport.height / 2.0
        );
    }
}
