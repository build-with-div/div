//! Drag and drop: move a card from one list to another.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

/// The cards, each with the column it is in.
type Cards = Signal<Vec<(&'static str, &'static str)>>;

fn column(cards: Cards, name: &'static str) -> ViewNode {
    let over = |event: &Event| {
        // Accept the drop. Without prevent_default no `drop` follows.
        event.prevent_default();
        if let Some(data) = event.data_transfer() {
            data.set_drop_effect("move");
        }
    };
    let dropped = move |event: &Event| {
        event.prevent_default();
        let Some(data) = event.data_transfer() else {
            return;
        };
        let title = data.get_data("text/plain");
        cards.update(|all| {
            for card in all.iter_mut().filter(|card| card.0 == title) {
                card.1 = name;
            }
        });
    };
    let mine = move || {
        let mut all = cards.get();
        all.retain(|card| card.1 == name);
        all
    };
    let row = |(title, _): (&'static str, &'static str)| {
        let start = move |event: &Event| {
            if let Some(data) = event.data_transfer() {
                data.set_data("text/plain", title);
                data.set_effect_allowed("move");
            }
        };
        view! { <div id={title} draggable="true" on:dragstart={start}>{title}</div> }
    };
    view! {
        <div id={name} style:width="120px" style:height="120px" on:dragover={over} on:drop={dropped}>
            {For(mine, |card| card.0, row)}
        </div>
    }
}

fn board() -> ViewNode {
    let cards = create_signal(vec![("paint", "todo"), ("sand", "todo")]);
    view! {
        <div style:display="flex">
            {column(cards, "todo")}
            {column(cards, "done")}
        </div>
    }
}

#[test]
fn a_card_moves_to_the_other_column() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(board);
    let from = app.center_of(&app.by_id("paint"));
    let to = app.center_of(&app.by_id("done"));
    app.drag(from, to, 4);
    assert_eq!(app.by_id("done").text_content().unwrap(), "paint");
    assert_eq!(app.by_id("todo").text_content().unwrap(), "sand");
}
