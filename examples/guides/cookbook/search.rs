//! Filter a list as the user types.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

const FRUIT: [&str; 4] = ["Apple", "Banana", "Cherry", "Pineapple"];

fn search() -> ViewNode {
    let query = create_signal(String::new());
    let matches = move || {
        let query = query.get().to_lowercase();
        FRUIT
            .into_iter()
            .filter(|name| name.to_lowercase().contains(&query))
            .collect::<Vec<_>>()
    };
    view! {
        <div>
            <input id="query" type="search" on:input={move |event: &Event| {
                let input = event.target().expect("an input event has a target");
                query.set(input.control_value().ok().flatten().unwrap_or_default());
            }} />
            <ul>
                {For(matches, |name| *name, |name| view! { <li>{name}</li> })}
            </ul>
        </div>
    }
}

#[test]
fn only_matches_stay() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0)).mount(search);
    app.click(&app.by_id("query"));
    app.type_text("apple");
    assert!(app.find_text("Apple").is_some());
    assert!(app.find_text("Pineapple").is_some());
    assert!(app.find_text("Banana").is_none());
}
