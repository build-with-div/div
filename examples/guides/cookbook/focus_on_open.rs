//! Put the cursor in a field when it appears.

use div::prelude::*;
use div::task::spawn_local;
#[cfg(test)]
use div::testing::TestApp;

fn add_item() -> ViewNode {
    let adding = create_signal(false);
    view! {
        <div>
            <button id="add" on:click={move |_| adding.set(true)}>"Add"</button>
            {Show(
                move || adding.get(),
                || view! { <span></span> },
                || view! {
                    // The element is not in the page yet, so focus it in a task.
                    <input id="title" ref={|input: &Element| {
                        let input = input.clone();
                        spawn_local(async move { let _ = input.focus(); }).detach();
                    }} />
                },
            )}
        </div>
    }
}

#[test]
fn typing_goes_to_the_new_field() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(add_item);
    app.click(&app.by_id("add"));
    app.run_until_idle();
    app.type_text("Milk");
    let value = app.by_id("title").control_value().unwrap();
    assert_eq!(value.as_deref(), Some("Milk"));
}
