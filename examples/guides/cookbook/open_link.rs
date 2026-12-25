//! A link that opens in the user's browser. A click on `<a href>` does nothing
//! by itself.

use div::prelude::*;
use div::shell;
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
fn the_link_keeps_its_address() {
    // Not clicked here: a test must not start a browser.
    let app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(footer);
    let href = app.by_id("link").get_attribute("href").unwrap();
    assert_eq!(href.as_deref(), Some("https://div.build"));
}
