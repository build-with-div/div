//! A link that opens in the user's browser. A click on `<a href>` does nothing
//! by itself.

use div::prelude::*;
use div::shell;
#[cfg(test)]
use div::testing::TestApp;

fn footer() -> ViewNode {
    let message = create_signal(String::new());
    let open = move |event: &Event| {
        event.prevent_default();
        if let Err(error) = shell::open_url("https://div.build") {
            message.set(error.to_string());
        }
    };
    view! {
        <p>
            <a id="link" href="https://div.build" on:click={open}>"Website"</a>
            {message.get()}
        </p>
    }
}

#[test]
fn a_click_hands_the_link_to_the_browser() {
    // No browser starts in a test: the app keeps what it would have opened.
    let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(footer);
    app.click(&app.by_id("link"));
    let opened = app.headless().take_opened();
    assert_eq!(opened, [shell::Opened::Url("https://div.build".to_owned())]);
}
