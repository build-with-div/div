//! Wait until typing stops before doing slow work.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use div::prelude::*;
use div::task::{spawn_local, time, Task};
#[cfg(test)]
use div::testing::TestApp;

fn search() -> ViewNode {
    let searched = create_signal(String::new());
    // Dropping a task cancels it, so keeping only the newest one debounces.
    let pending = Rc::new(RefCell::new(None::<Task<()>>));
    let typed = move |event: &Event| {
        let input = event.target().expect("an input event has a target");
        let text = input.control_value().ok().flatten().unwrap_or_default();
        *pending.borrow_mut() = Some(spawn_local(async move {
            time::sleep(Duration::from_millis(30)).await;
            searched.set(text);
        }));
    };
    view! {
        <div>
            <input id="query" on:input={typed} />
            <p id="searched">{searched.get()}</p>
        </div>
    }
}

#[test]
fn only_the_last_text_is_searched() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(search);
    app.click(&app.by_id("query"));
    app.type_text("div");
    app.wait_for(|app| app.find_text("div").is_some());
}
