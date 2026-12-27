//! Show a field's error while the user types.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn email_field() -> ViewNode {
    let email = create_signal(String::new());
    let error = move || {
        let text = email.get();
        if text.is_empty() || text.contains('@') {
            ""
        } else {
            "An address needs an @."
        }
    };
    view! {
        <div>
            <label for="email">"Email"</label>
            <input id="email" prop:value={email.get()} on:input={move |event: &Event| {
                let input = event.target().expect("an input event has a target");
                email.set(input.control_value().ok().flatten().unwrap_or_default());
            }} />
            <p id="error">{error()}</p>
        </div>
    }
}

#[test]
fn the_error_follows_the_text() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(email_field);
    app.click(&app.by_id("email"));
    app.type_text("ada");
    assert_eq!(
        app.by_id("error").text_content().unwrap(),
        "An address needs an @."
    );
    app.type_text("@example.com");
    assert_eq!(app.by_id("error").text_content().unwrap(), "");
}
