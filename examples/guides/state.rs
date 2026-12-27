//! State: signals hold values, memos derive them, effects react to them and
//! context hands them to components further down.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

#[derive(Clone, Copy)]
struct Cart {
    count: Signal<u32>,
}

#[component]
fn AddButton() -> ViewNode {
    let cart = expect_context::<Cart>();
    view! {
        <button id="add" on:click={move |_| cart.count.update(|n| *n += 1)}>"Add"</button>
    }
}

fn shop() -> ViewNode {
    let cart = Cart {
        count: create_signal(0),
    };
    provide_context(cart);
    let total = create_memo(move || cart.count.get() * 3);
    create_effect(move || {
        let title = format!("Cart ({})", cart.count.get());
        current_document()
            .body()
            .set_attribute("data-title", &title)
            .expect("the body takes attributes");
    });
    view! {
        <div>
            <AddButton />
            <p id="total">{format!("Total: {} EUR", total.get())}</p>
        </div>
    }
}

#[test]
fn a_click_updates_the_memo_and_the_effect() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(shop);
    app.click(&app.by_id("add"));
    app.click(&app.by_id("add"));
    assert_eq!(app.by_id("total").text_content().unwrap(), "Total: 6 EUR");
    let body = app.document().body();
    assert_eq!(
        body.get_attribute("data-title").unwrap().as_deref(),
        Some("Cart (2)")
    );
}
