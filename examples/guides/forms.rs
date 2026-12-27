//! Forms: labels, live control values, validation in Rust and `submit`.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn signup() -> ViewNode {
    let name = create_signal(String::new());
    let news = create_signal(false);
    let error = create_signal(String::new());
    let sent = create_signal(String::new());

    let submit = move |event: &Event| {
        // There is no page to leave; prevent_default keeps the habit of the web.
        event.prevent_default();
        if name.get().trim().is_empty() {
            error.set("Enter a name.".to_owned());
            return;
        }
        error.set(String::new());
        let extra = if news.get() { " with news" } else { "" };
        sent.set(format!("Welcome, {}{extra}", name.get().trim()));
    };
    let typed = move |event: &Event| {
        let input = event.target().expect("an input event has a target");
        name.set(input.control_value().ok().flatten().unwrap_or_default());
    };
    let toggled = move |event: &Event| {
        let input = event.target().expect("a change event has a target");
        news.set(input.is_checked().unwrap_or(false));
    };

    view! {
        <form id="form" on:submit={submit}>
            <label for="name">"Name"</label>
            <input id="name" prop:value={name.get()} on:input={typed} />
            <label id="news-label">
                <input id="news" type="checkbox" on:change={toggled} />
                "Send me news"
            </label>
            <button id="send" type="submit">"Sign up"</button>
            <button type="reset" on:click={move |_| name.set(String::new())}>"Clear"</button>
            <p id="error">{error.get()}</p>
            <p id="sent">{sent.get()}</p>
        </form>
    }
}

#[test]
fn an_empty_name_is_refused_and_enter_submits() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(signup);
    app.click(&app.by_id("send"));
    assert_eq!(app.by_id("error").text_content().unwrap(), "Enter a name.");

    app.click(&app.by_id("name"));
    app.type_text("Ada");
    app.click(&app.by_id("news-label"));
    app.click(&app.by_id("name"));
    app.press(Key::Enter);
    assert_eq!(
        app.by_id("sent").text_content().unwrap(),
        "Welcome, Ada with news"
    );
}
